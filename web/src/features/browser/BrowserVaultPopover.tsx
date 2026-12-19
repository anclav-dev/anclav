/* Browser toolbar «Vault + TOTP» popover shared by embedded `BrowserPane` and
   standalone `BrowserWindow`. Lazy-loads scoped Vault entries when opened,
   ticks live wall-clock TOTP codes, and supports 1-click Copy or direct RFB
   Paste (username, password, or TOTP) directly into the focused guest browser
   input without ever touching the host OS clipboard or pulling secrets into JS. */
import { useCallback, useEffect, useMemo, useState } from 'react'
import { ArrowLeftIcon, CheckIcon, ClipboardPasteIcon, CopyIcon, KeyRoundIcon, PlusIcon, ShieldCheckIcon } from 'lucide-react'

import {
  api, errorMessage, type VaultCopyField, type VaultEntrySummary, type VaultPasteField,
} from '~/shared/api'
import { formatTotpCode, useLiveTotp } from '~/shared/hooks/useLiveTotp'
import { t } from '~/shared/i18n'
import { Button, IconButton, InlineButton } from '~/shared/ui/button'
import { showError } from '~/shared/ui/error-toast'
import { SearchInput } from '~/shared/ui/input-group'
import { Popover, PopoverPopup, PopoverTrigger } from '~/shared/ui/popover'
import { RowsSkeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

import { BrowserVaultAddForm } from './BrowserVaultAddForm'
import { FullText, Hint } from '~/shared/ui/hint'

const COPIED_FEEDBACK_MS = 1600

function matchesVaultQuery(entry: VaultEntrySummary, needle: string): boolean {
  if (!needle) return true
  return entry.label.toLowerCase().includes(needle)
    || entry.username.toLowerCase().includes(needle)
    || (entry.url?.toLowerCase().includes(needle) ?? false)
}

function VaultTotpBadge({
  profileId,
  entryId,
  updatedAtUnix,
  copied,
  disabled,
  onCopy,
}: {
  profileId: string
  entryId: string
  updatedAtUnix: number
  copied: boolean
  disabled: boolean
  onCopy: () => void
}) {
  const totp = useLiveTotp(profileId, entryId, updatedAtUnix)
  if (!totp) return null
  return (
    <Hint wrap text={t('Copy this one-time code; the seconds show how long it stays valid')}>
    <Button
      size="micro"
      variant="outline"
      disabled={disabled}
      onClick={onCopy}
      className="font-mono tabular-nums"
    >
      {copied ? <CheckIcon aria-hidden /> : <ShieldCheckIcon aria-hidden />}
      <span>{formatTotpCode(totp.code)}</span>
      <span className="text-muted-foreground">{totp.remainingSecs}s</span>
    </Button>
    </Hint>
  )
}

function VaultEntryRow({
  profileId,
  entry,
  busyKey,
  copiedKey,
  onCopy,
  onPaste,
}: {
  profileId: string
  entry: VaultEntrySummary
  busyKey: string | null
  copiedKey: string | null
  onCopy: (entry: VaultEntrySummary, field: VaultCopyField) => void
  onPaste: (entry: VaultEntrySummary, field: VaultPasteField) => void
}) {
  const keyOf = (action: string) => `${entry.id}:${action}`
  const fields: Array<{ field: VaultPasteField; pasteLabel: string; copyLabel: string }> = [
    ...(entry.username ? [{ field: 'username' as const, pasteLabel: t('Paste user'), copyLabel: t('Copy user') }] : []),
    ...(entry.hasSecret ? [{ field: 'secret' as const, pasteLabel: t('Paste pass'), copyLabel: t('Copy pass') }] : []),
    ...(entry.hasTotp ? [{ field: 'totp' as const, pasteLabel: t('Paste TOTP'), copyLabel: t('Copy TOTP') }] : []),
  ]

  return (
    <div className="flex flex-col gap-1.5 border-t border-border/60 px-3 py-2.5 first:border-t-0">
      <div className="flex items-start justify-between gap-2">
        <div className="flex min-w-0 flex-1 flex-col">
          <FullText text={entry.label} className="text-xs font-medium text-foreground" />
          {entry.username ? (
            <FullText text={entry.username} className="font-mono text-2xs text-muted-foreground" />
          ) : entry.url ? (
            <FullText text={entry.url} className="font-mono text-2xs text-muted-foreground" />
          ) : null}
        </div>
        {entry.hasTotp ? (
          <VaultTotpBadge
            profileId={profileId}
            entryId={entry.id}
            updatedAtUnix={entry.updatedAtUnix}
            copied={copiedKey === keyOf('totp')}
            disabled={busyKey !== null}
            onCopy={() => onCopy(entry, 'totp')}
          />
        ) : null}
      </div>
      {fields.length > 0 ? (
        <div className="flex flex-col gap-1">
          <div className="flex flex-wrap items-center gap-1">
            {fields.map(({ field, pasteLabel }) => (
              <Hint wrap key={`paste:${field}`} text={t('Type it into the chosen field on the page, without the clipboard')}>
              <Button
                size="micro"
                variant="secondary"
                disabled={busyKey !== null}
                onClick={() => onPaste(entry, field)}
              >
                {busyKey === keyOf(`paste:${field}`) ? <Spinner size="xs" /> : <ClipboardPasteIcon aria-hidden />}
                {pasteLabel}
              </Button>
              </Hint>
            ))}
          </div>
          <div className="flex flex-wrap items-center gap-1">
            {fields.map(({ field, copyLabel }) => (
              <Hint wrap key={`copy:${field}`}
                text={field === 'username' ? t('Copy to your clipboard') : t('Copy to your clipboard; it clears itself in 30 seconds')}>
              <Button
                size="micro"
                variant="outline"
                disabled={busyKey !== null}
                onClick={() => onCopy(entry, field)}
              >
                {copiedKey === keyOf(field) ? <CheckIcon aria-hidden /> : <CopyIcon aria-hidden />}
                {copyLabel}
              </Button>
              </Hint>
            ))}
          </div>
        </div>
      ) : null}
    </div>
  )
}

function useVaultPopoverState(
  profileId: string,
  onFocusBrowser?: () => void,
  onSuppressClipboard?: (on: boolean) => void,
) {
  const [open, setOpen] = useState(false)
  const [entries, setEntries] = useState<VaultEntrySummary[] | null>(null)
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [loadFailed, setLoadFailed] = useState(false)
  const [query, setQuery] = useState('')
  const [busyKey, setBusyKey] = useState<string | null>(null)
  const [copiedKey, setCopiedKey] = useState<string | null>(null)
  const [adding, setAdding] = useState(false)

  const loadEntries = useCallback(() => {
    setLoading(true)
    setError(null)
    setLoadFailed(false)
    api.listVaultEntries(profileId)
      .then(
        list => { setEntries(list); setLoadFailed(false) },
        (e: unknown) => { setError(errorMessage(e)); setLoadFailed(true) },
      )
      .finally(() => setLoading(false))
  }, [profileId])

  useEffect(() => {
    if (!copiedKey) return
    const timer = window.setTimeout(() => setCopiedKey(null), COPIED_FEEDBACK_MS)
    return () => window.clearTimeout(timer)
  }, [copiedKey])

  const filtered = useMemo(() => {
    if (!entries) return []
    const needle = query.trim().toLowerCase()
    return entries.filter(e => matchesVaultQuery(e, needle))
  }, [entries, query])

  const handleOpenChange = (next: boolean) => {
    setOpen(next)
    if (next) loadEntries()
    else { setQuery(''); setAdding(false) }
  }

  const handleSaved = (entry: VaultEntrySummary) => {
    setEntries(prev => (prev ? [entry, ...prev.filter(e => e.id !== entry.id)] : [entry]))
    setAdding(false)
    showToast(t('Saved'), 'success')
  }

  const handleCopy = (entry: VaultEntrySummary, field: VaultCopyField) => {
    const key = `${entry.id}:${field}`
    setBusyKey(key)
    setError(null)
    api.copyVaultField(profileId, entry.id, field)
      .then(() => {
        setCopiedKey(key)
        showToast(field === 'username' ? t('Copied') : t('Copied (clears in 30s)'))
      }, (e: unknown) => setError(errorMessage(e)))
      .finally(() => setBusyKey(null))
  }

  const handlePaste = (entry: VaultEntrySummary, field: VaultPasteField) => {
    const key = `${entry.id}:paste:${field}`
    setBusyKey(key)
    setError(null)
    setOpen(false)
    onSuppressClipboard?.(true)
    onFocusBrowser?.()
    window.requestAnimationFrame(() => {
      onFocusBrowser?.()
      api.pasteVaultFieldToBrowser(profileId, entry.id, field)
        .then(undefined, (e: unknown) => {
          setError(errorMessage(e))
          showError(e)
        })
        .finally(() => {
          onSuppressClipboard?.(false)
          setBusyKey(null)
        })
    })
  }

  return {
    open, entries, loading, error, loadFailed, query, setQuery, busyKey, copiedKey, adding, setAdding,
    filtered, loadEntries, handleOpenChange, handleCopy, handlePaste, handleSaved,
  }
}

function VaultPopoverBody({
  profileId, entries, loading, error, loadFailed, query, onQuery, filtered, busyKey, copiedKey,
  onCopy, onPaste, onAdd, onRetry,
}: {
  profileId: string
  entries: VaultEntrySummary[] | null
  loading: boolean
  error: string | null
  loadFailed: boolean
  query: string
  onQuery: (v: string) => void
  filtered: VaultEntrySummary[]
  busyKey: string | null
  copiedKey: string | null
  onCopy: (entry: VaultEntrySummary, field: VaultCopyField) => void
  onPaste: (entry: VaultEntrySummary, field: VaultPasteField) => void
  onAdd: () => void
  onRetry: () => void
}) {
  const totpEntries = filtered.filter(e => e.hasTotp)
  const otherEntries = filtered.filter(e => !e.hasTotp)
  const renderRow = (entry: VaultEntrySummary) => (
    <VaultEntryRow key={entry.id} profileId={profileId} entry={entry}
      busyKey={busyKey} copiedKey={copiedKey} onCopy={onCopy} onPaste={onPaste} />
  )
  const fatalLoadError = Boolean(error && (!entries || (loadFailed && entries.length === 0)))
  return (
    <>
      {entries && entries.length > 0 ? (
        <div className="border-b border-border/60 px-2.5 py-2">
          <SearchInput size="compact" value={query} aria-label={t('Filter vault entries')}
            placeholder={t('Filter by title, user, or site…')} onChange={e => onQuery(e.currentTarget.value)} />
        </div>
      ) : null}
      {error && !fatalLoadError ? (
        <div role="alert" className="flex flex-wrap items-center gap-x-2 px-3 py-2 text-xs text-destructive-foreground">
          <VisibleText text={error} />
          {loadFailed ? <InlineButton tone="muted" onClick={onRetry}>{t('Retry')}</InlineButton> : null}
        </div>
      ) : null}
      {loading && !entries ? (
        <RowsSkeleton rows={3} size="dense" label={t('Loading Vault')} className="px-3 py-2" />
      ) : fatalLoadError ? (
        <div className="flex flex-col items-start gap-2 px-3 py-4">
          <p role="alert" className="text-xs text-destructive-foreground"><VisibleText text={error ?? ''} /></p>
          <Button size="xs" variant="outline" onClick={onRetry}>{t('Retry')}</Button>
        </div>
      ) : !entries || entries.length === 0 ? (
        <div className="flex flex-col items-start gap-2 px-3 py-4">
          <p className="text-xs text-muted-foreground">{t('No vault entries for this profile yet.')}</p>
          <Button size="xs" variant="outline" onClick={onAdd}><PlusIcon aria-hidden />{t('Add entry')}</Button>
        </div>
      ) : filtered.length === 0 ? (
        <p className="px-3 py-4 text-xs text-muted-foreground">{t('No matching vault entries.')}</p>
      ) : (
        <div className="max-h-72 overflow-y-auto">
          {totpEntries.length > 0 ? (
            <div data-vault-group="totp">
              <div className="px-3 pt-2 pb-1 text-2xs font-medium uppercase tracking-[0.08em] text-muted-foreground">{t('2FA')}</div>
              <div>{totpEntries.map(renderRow)}</div>
            </div>
          ) : null}
          {otherEntries.length > 0 ? (
            <div data-vault-group="logins" className={totpEntries.length > 0 ? 'border-t border-border/60' : undefined}>
              {totpEntries.length > 0 ? (
                <div className="px-3 pt-2 pb-1 text-2xs font-medium uppercase tracking-[0.08em] text-muted-foreground">{t('Logins')}</div>
              ) : null}
              <div>{otherEntries.map(renderRow)}</div>
            </div>
          ) : null}
        </div>
      )}
    </>
  )
}

export function BrowserVaultPopover({
  profileId,
  onFocusBrowser,
  onSuppressClipboard,
}: {
  profileId: string
  onFocusBrowser?: () => void
  onSuppressClipboard?: (on: boolean) => void
}) {
  const {
    open, entries, loading, error, loadFailed, query, setQuery, busyKey, copiedKey, adding, setAdding,
    filtered, loadEntries, handleOpenChange, handleCopy, handlePaste, handleSaved,
  } = useVaultPopoverState(profileId, onFocusBrowser, onSuppressClipboard)

  return (
    <Popover open={open} onOpenChange={handleOpenChange}>
      <PopoverTrigger render={<IconButton label={t('Vault')} hint={t('Saved logins and one-time codes of this profile')} aria-expanded={open} />}>
        <KeyRoundIcon aria-hidden />
      </PopoverTrigger>
      <PopoverPopup align="end" width="md" padding="none" finalFocus={false}>
        <div className="flex flex-col">
          <div className="flex items-center justify-between gap-2 border-b border-border/60 px-3 py-2">
            <div className="flex items-center gap-1.5">
              {adding ? (
                <IconButton label={t('Back')} hint={t('Back to the list without saving')} onClick={() => setAdding(false)}>
                  <ArrowLeftIcon aria-hidden />
                </IconButton>
              ) : null}
              <span className="text-xs font-medium text-foreground">
                {adding ? t('Add entry') : t('Vault')}
              </span>
              {!adding && entries && entries.length > 0 ? (
                <span className="text-2xs text-muted-foreground tabular-nums">{entries.length}</span>
              ) : null}
            </div>
            {!adding ? (
              <IconButton label={t('Add entry')} hint={t('Save a new login for this profile')} onClick={() => setAdding(true)}>
                <PlusIcon aria-hidden />
              </IconButton>
            ) : null}
          </div>
          {adding ? (
            <BrowserVaultAddForm profileId={profileId} onCancel={() => setAdding(false)} onSaved={handleSaved} />
          ) : (
            <VaultPopoverBody
              profileId={profileId} entries={entries} loading={loading} error={error} loadFailed={loadFailed}
              query={query} onQuery={setQuery} filtered={filtered} busyKey={busyKey}
              copiedKey={copiedKey} onCopy={handleCopy} onPaste={handlePaste}
              onAdd={() => setAdding(true)} onRetry={loadEntries}
            />
          )}
        </div>
      </PopoverPopup>
    </Popover>
  )
}
