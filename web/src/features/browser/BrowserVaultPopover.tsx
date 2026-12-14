/* Browser toolbar «Vault + TOTP» popover shared by embedded `BrowserPane` and
   standalone `BrowserWindow`. Lazy-loads scoped Vault entries when opened,
   ticks live TOTP codes, and supports 1-click Copy user / Copy pass / Copy TOTP
   and direct Paste into the focused guest browser input. */
import { useCallback, useEffect, useMemo, useState } from 'react'
import { ArrowLeftIcon, CheckIcon, ClipboardPasteIcon, CopyIcon, KeyRoundIcon, PlusIcon, ShieldCheckIcon } from 'lucide-react'

import {
  api, errorMessage, type TotpCodeView, type VaultCopyField, type VaultEntrySummary,
} from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button, IconButton } from '~/shared/ui/button'
import { SearchInput } from '~/shared/ui/input-group'
import { Popover, PopoverPopup, PopoverTrigger } from '~/shared/ui/popover'
import { RowsSkeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

import { BrowserVaultAddForm } from './BrowserVaultAddForm'

const COPIED_FEEDBACK_MS = 1600
const TOTP_TICK_MS = 1000

function formatTotpCode(code: string): string {
  const clean = code.replace(/\s+/g, '')
  if (clean.length === 6) return `${clean.slice(0, 3)} ${clean.slice(3)}`
  return clean
}

function matchesVaultQuery(entry: VaultEntrySummary, needle: string): boolean {
  if (!needle) return true
  return entry.label.toLowerCase().includes(needle)
    || entry.username.toLowerCase().includes(needle)
    || (entry.url?.toLowerCase().includes(needle) ?? false)
}

function VaultTotpBadge({
  profileId,
  entryId,
  copied,
  disabled,
  onCopy,
}: {
  profileId: string
  entryId: string
  copied: boolean
  disabled: boolean
  onCopy: () => void
}) {
  const [totp, setTotp] = useState<TotpCodeView | null>(null)
  const needsFetch = totp === null || totp.remainingSecs <= 0

  useEffect(() => {
    if (!needsFetch) return
    let active = true
    api.vaultTotpCode(profileId, entryId)
      .then(next => { if (active) setTotp(next) }, () => {})
    return () => { active = false }
  }, [profileId, entryId, needsFetch])

  const ticking = totp !== null && totp.remainingSecs > 0
  useEffect(() => {
    if (!ticking) return
    const timer = window.setInterval(() => {
      setTotp(prev => (prev && prev.remainingSecs > 0
        ? { ...prev, remainingSecs: prev.remainingSecs - 1 }
        : prev))
    }, TOTP_TICK_MS)
    return () => window.clearInterval(timer)
  }, [ticking])

  if (!totp) return null
  return (
    <Button
      size="micro"
      variant="outline"
      disabled={disabled}
      onClick={onCopy}
      title={t('Copy TOTP')}
      className="font-mono tabular-nums"
    >
      {copied ? <CheckIcon aria-hidden /> : <ShieldCheckIcon aria-hidden />}
      <span>{formatTotpCode(totp.code)}</span>
      <span className="text-muted-foreground">{totp.remainingSecs}s</span>
    </Button>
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
  onPaste: (entry: VaultEntrySummary) => void
}) {
  const keyOf = (action: string) => `${entry.id}:${action}`
  const pasteField: VaultCopyField | null = entry.hasSecret
    ? 'secret'
    : entry.username
      ? 'username'
      : entry.hasTotp
        ? 'totp'
        : null

  return (
    <div className="flex flex-col gap-1.5 border-t border-border/60 px-3 py-2.5 first:border-t-0">
      <div className="flex items-start justify-between gap-2">
        <div className="flex min-w-0 flex-1 flex-col">
          <span className="truncate text-xs font-medium text-foreground">
            <VisibleText text={entry.label} />
          </span>
          {entry.username ? (
            <span className="truncate font-mono text-2xs text-muted-foreground">
              <VisibleText text={entry.username} />
            </span>
          ) : entry.url ? (
            <span className="truncate font-mono text-2xs text-muted-foreground">
              <VisibleText text={entry.url} />
            </span>
          ) : null}
        </div>
        {entry.hasTotp ? (
          <VaultTotpBadge
            profileId={profileId}
            entryId={entry.id}
            copied={copiedKey === keyOf('totp')}
            disabled={busyKey !== null}
            onCopy={() => onCopy(entry, 'totp')}
          />
        ) : null}
      </div>
      <div className="flex flex-wrap items-center gap-1">
        {entry.username ? (
          <Button
            size="micro"
            variant="outline"
            disabled={busyKey !== null}
            onClick={() => onCopy(entry, 'username')}
          >
            {copiedKey === keyOf('username') ? <CheckIcon aria-hidden /> : <CopyIcon aria-hidden />}
            {t('Copy user')}
          </Button>
        ) : null}
        {entry.hasSecret ? (
          <Button
            size="micro"
            variant="outline"
            disabled={busyKey !== null}
            onClick={() => onCopy(entry, 'secret')}
          >
            {copiedKey === keyOf('secret') ? <CheckIcon aria-hidden /> : <CopyIcon aria-hidden />}
            {t('Copy pass')}
          </Button>
        ) : null}
        {entry.hasTotp ? (
          <Button
            size="micro"
            variant="outline"
            disabled={busyKey !== null}
            onClick={() => onCopy(entry, 'totp')}
          >
            {copiedKey === keyOf('totp') ? <CheckIcon aria-hidden /> : <CopyIcon aria-hidden />}
            {t('Copy TOTP')}
          </Button>
        ) : null}
        {pasteField ? (
          <Button
            size="micro"
            variant="secondary"
            disabled={busyKey !== null}
            onClick={() => onPaste(entry)}
          >
            {busyKey === keyOf('paste') ? <Spinner size="xs" /> : <ClipboardPasteIcon aria-hidden />}
            {t('Paste')}
          </Button>
        ) : null}
      </div>
    </div>
  )
}

function useVaultPopoverState(profileId: string, onPasteText: (text: string) => void) {
  const [open, setOpen] = useState(false)
  const [entries, setEntries] = useState<VaultEntrySummary[] | null>(null)
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [query, setQuery] = useState('')
  const [busyKey, setBusyKey] = useState<string | null>(null)
  const [copiedKey, setCopiedKey] = useState<string | null>(null)
  const [adding, setAdding] = useState(false)

  const loadEntries = useCallback(() => {
    setLoading(true)
    setError(null)
    api.listVaultEntries(profileId)
      .then(list => setEntries(list), (e: unknown) => setError(errorMessage(e)))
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

  const handlePaste = (entry: VaultEntrySummary) => {
    const field: VaultCopyField = entry.hasSecret ? 'secret' : entry.username ? 'username' : 'totp'
    const key = `${entry.id}:paste`
    setBusyKey(key)
    setError(null)
    api.copyVaultField(profileId, entry.id, field)
      .then(() => api.browserPaste())
      .then(text => {
        setOpen(false)
        onPasteText(text)
      }, (e: unknown) => setError(errorMessage(e)))
      .finally(() => setBusyKey(null))
  }

  return {
    open, entries, loading, error, query, setQuery, busyKey, copiedKey, adding, setAdding,
    filtered, handleOpenChange, handleCopy, handlePaste, handleSaved,
  }
}

function VaultPopoverBody({
  profileId, entries, loading, error, query, onQuery, filtered, busyKey, copiedKey, onCopy, onPaste, onAdd,
}: {
  profileId: string
  entries: VaultEntrySummary[] | null
  loading: boolean
  error: string | null
  query: string
  onQuery: (v: string) => void
  filtered: VaultEntrySummary[]
  busyKey: string | null
  copiedKey: string | null
  onCopy: (entry: VaultEntrySummary, field: VaultCopyField) => void
  onPaste: (entry: VaultEntrySummary) => void
  onAdd: () => void
}) {
  const totpEntries = filtered.filter(e => e.hasTotp)
  const otherEntries = filtered.filter(e => !e.hasTotp)
  const renderRow = (entry: VaultEntrySummary) => (
    <VaultEntryRow key={entry.id} profileId={profileId} entry={entry}
      busyKey={busyKey} copiedKey={copiedKey} onCopy={onCopy} onPaste={onPaste} />
  )
  return (
    <>
      {entries && entries.length > 0 ? (
        <div className="border-b border-border/60 px-2.5 py-2">
          <SearchInput size="compact" value={query} aria-label={t('Filter vault entries')}
            placeholder={t('Filter by title, user, or site…')} onChange={e => onQuery(e.currentTarget.value)} />
        </div>
      ) : null}
      {error ? (
        <p role="alert" className="px-3 py-2 text-xs text-destructive-foreground"><VisibleText text={error} /></p>
      ) : null}
      {loading && !entries ? (
        <RowsSkeleton rows={3} size="dense" label={t('Loading Vault')} className="px-3 py-2" />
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
  onPasteText,
}: {
  profileId: string
  onPasteText: (text: string) => void
}) {
  const {
    open, entries, loading, error, query, setQuery, busyKey, copiedKey, adding, setAdding,
    filtered, handleOpenChange, handleCopy, handlePaste, handleSaved,
  } = useVaultPopoverState(profileId, onPasteText)

  return (
    <Popover open={open} onOpenChange={handleOpenChange}>
      <PopoverTrigger render={<IconButton label={t('Vault')} aria-expanded={open} />}>
        <KeyRoundIcon aria-hidden />
      </PopoverTrigger>
      <PopoverPopup align="end" width="md" padding="none">
        <div className="flex flex-col">
          <div className="flex items-center justify-between gap-2 border-b border-border/60 px-3 py-2">
            <div className="flex items-center gap-1.5">
              {adding ? (
                <IconButton label={t('Back')} onClick={() => setAdding(false)}>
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
              <IconButton label={t('Add entry')} onClick={() => setAdding(true)}>
                <PlusIcon aria-hidden />
              </IconButton>
            ) : null}
          </div>
          {adding ? (
            <BrowserVaultAddForm profileId={profileId} onCancel={() => setAdding(false)} onSaved={handleSaved} />
          ) : (
            <VaultPopoverBody
              profileId={profileId} entries={entries} loading={loading} error={error}
              query={query} onQuery={setQuery} filtered={filtered} busyKey={busyKey}
              copiedKey={copiedKey} onCopy={handleCopy} onPaste={handlePaste} onAdd={() => setAdding(true)}
            />
          )}
        </div>
      </PopoverPopup>
    </Popover>
  )
}
