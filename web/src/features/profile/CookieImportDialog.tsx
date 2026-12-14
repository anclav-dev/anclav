/* Cookie import preview dialog: shows cookie counts, skipped/expired entries,
   per-domain checkboxes, optional browser/device fingerprint metadata,
   cleans up uncommitted host tokens on unmount/close, and handles closing a
   running browser smoothly on confirm. */
import { useEffect, useRef, useState } from 'react'
import { DownloadIcon, InfoIcon } from 'lucide-react'

import {
  api, type BrowserSettingsView, type CookieImportFormat, type CookieImportPreview,
} from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { Badge } from '~/shared/ui/badge'
import { Button } from '~/shared/ui/button'
import { Checkbox } from '~/shared/ui/checkbox'
import {
  Dialog, DialogClose, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { FailureNote } from '~/shared/ui/failure-note'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

import { buildDomainFilters, hasSelectedCookies } from './cookie-dialog-model'
import { DomainChecklist, FingerprintSummaryCard } from './CookieDialogParts'

function formatLabel(format: CookieImportFormat): string {
  switch (format) {
    case 'json': return 'JSON'
    case 'netscape': return 'cookies.txt'
    case 'session_bundle': return t('Session bundle')
  }
}

export function CookieImportDialog({ profileId, preview, browserRunning, onClose, onCommitted }: {
  profileId: string
  preview: CookieImportPreview | null
  browserRunning: boolean
  onClose: () => void
  onCommitted: (view: BrowserSettingsView) => void
}) {
  const [deselected, setDeselected] = useState<ReadonlySet<string>>(() => new Set())
  const [includeOmitted, setIncludeOmitted] = useState(true)
  const [applyFingerprint, setApplyFingerprint] = useState(true)
  const [committing, setCommitting] = useState(false)
  const [error, setError] = useState<unknown>(null)
  const [lastToken, setLastToken] = useState<string | null>(null)
  const committedRef = useRef<string | null>(null)

  if (preview && preview.token !== lastToken) {
    setLastToken(preview.token)
    setDeselected(new Set())
    setIncludeOmitted(true)
    setApplyFingerprint(preview.fingerprint !== null)
    setError(null)
  }

  const activeToken = preview?.token ?? null
  useEffect(() => {
    if (!activeToken) return
    return () => {
      if (committedRef.current !== activeToken) {
        void api.discardCookieSession(activeToken).catch(() => {})
      }
    }
  }, [activeToken])

  const toggle = (domain: string, checked: boolean) => {
    setDeselected(prev => {
      const next = new Set(prev)
      if (checked) next.delete(domain)
      else next.add(domain)
      return next
    })
  }

  const willCloseBrowser = Boolean(preview?.browserRunning || browserRunning)
  const domains = preview?.domains ?? []
  const omittedDomains = preview?.omittedDomains ?? 0
  const canCommit = preview !== null && hasSelectedCookies(domains, deselected, includeOmitted, omittedDomains)

  const commit = () => {
    if (!preview || committing || !canCommit) return
    setCommitting(true)
    setError(null)
    const { selectedDomains, excludedDomains } = buildDomainFilters(
      domains, deselected, includeOmitted, omittedDomains,
    )
    // Always pass closeBrowserIfOpen = true; backend close_and_wait is a no-op when closed.
    api.commitCookieImport(
      profileId, preview.token, selectedDomains, excludedDomains,
      Boolean(preview.fingerprint && applyFingerprint), true,
    )
      .then(result => {
        committedRef.current = preview.token
        onCommitted(result.view)
        showToast(result.dropped > 0
          ? t('{n} cookies added; {dropped} entries of the file were not cookies', { n: result.cookies, dropped: result.dropped })
          : t('{n} cookies added', { n: result.cookies }))
        onClose()
      }, setError)
      .finally(() => setCommitting(false))
  }

  return (
    <Dialog open={preview !== null} onOpenChange={open => { if (!open && !committing) onClose() }}>
      <DialogPopup className="max-w-dialog-md dialog-h-lg">
        <DialogHeader>
          <DialogTitle>{t('Import cookies')}</DialogTitle>
        </DialogHeader>
        {preview ? (
          <ImportDialogBody
            preview={preview}
            deselected={deselected}
            includeOmitted={includeOmitted}
            applyFingerprint={applyFingerprint}
            willCloseBrowser={willCloseBrowser}
            committing={committing}
            error={error}
            onToggle={toggle}
            onSelectAll={() => { setDeselected(new Set()); setIncludeOmitted(true) }}
            onSelectNone={() => { setDeselected(new Set(preview.domains.map(d => d.domain))); setIncludeOmitted(false) }}
            onApplyFingerprintChange={setApplyFingerprint}
          />
        ) : null}
        <DialogFooter>
          <DialogClose render={<Button variant="ghost" disabled={committing} />}>{t('Cancel')}</DialogClose>
          <Button disabled={!canCommit || committing} onClick={commit}>
            {committing ? <Spinner /> : <DownloadIcon aria-hidden />}
            {t('Import cookies')}
          </Button>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}

function ImportDialogBody({
  preview, deselected, includeOmitted, applyFingerprint, willCloseBrowser, committing, error,
  onToggle, onSelectAll, onSelectNone, onApplyFingerprintChange,
}: {
  preview: CookieImportPreview
  deselected: ReadonlySet<string>
  includeOmitted: boolean
  applyFingerprint: boolean
  willCloseBrowser: boolean
  committing: boolean
  error: unknown
  onToggle: (domain: string, checked: boolean) => void
  onSelectAll: () => void
  onSelectNone: () => void
  onApplyFingerprintChange: (apply: boolean) => void
}) {
  return (
    <DialogPanel>
      <div className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
        <span className="truncate font-mono text-foreground">
          <VisibleText text={preview.fileName} />
        </span>
        <Badge size="sm" variant="quiet">{formatLabel(preview.format)}</Badge>
        <Badge size="sm" variant="secondary">
          {tn(preview.totalCookies, { one: '{n} cookie', other: '{n} cookies' })}
        </Badge>
        {preview.droppedEntries > 0 ? (
          <Badge size="sm" variant="quiet">
            {tn(preview.droppedEntries, { one: '{n} skipped', other: '{n} skipped' })}
          </Badge>
        ) : null}
        {preview.expiredCount > 0 ? (
          <Badge size="sm" variant="quiet">
            {tn(preview.expiredCount, { one: '{n} expired', other: '{n} expired' })}
          </Badge>
        ) : null}
      </div>

      <DomainChecklist
        domains={preview.domains}
        deselected={deselected}
        omittedDomains={preview.omittedDomains}
        includeOmitted={includeOmitted}
        disabled={committing}
        onToggle={onToggle}
        onSelectAll={onSelectAll}
        onSelectNone={onSelectNone}
      />

      {preview.fingerprint ? (
        <div className="space-y-2">
          <label className="flex cursor-pointer items-center gap-2 text-xs font-medium text-foreground">
            <Checkbox checked={applyFingerprint} disabled={committing}
              onCheckedChange={next => onApplyFingerprintChange(Boolean(next))} />
            <span>{t('Apply browser & device settings')}</span>
          </label>
          <FingerprintSummaryCard imported={preview.fingerprint} />
        </div>
      ) : null}

      {willCloseBrowser ? (
        <div role="note" className="flex items-start gap-2 rounded-md border border-border/60 bg-field px-3 py-2 text-xs text-muted-foreground">
          <InfoIcon aria-hidden className="mt-0.5 size-3.5 shrink-0 text-muted-foreground" />
          <span>{t('The browser will close briefly while cookies are imported.')}</span>
        </div>
      ) : null}

      {error ? <FailureNote error={error} /> : null}
    </DialogPanel>
  )
}
