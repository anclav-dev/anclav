/* Live cookie export dialog: reads cookies even while the browser is running,
   lets the person filter domains (including >500-domain exclude mode), choose
   JSON / cookies.txt / Session bundle, preview the browser & device fingerprint
   snapshot, copy to clipboard, or save to a private file. */
import { useEffect, useRef, useState } from 'react'
import { CopyIcon, DownloadIcon } from 'lucide-react'

import { api, type CookieExportFormat, type CookieExportPreview } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button, InlineButton } from '~/shared/ui/button'
import { Checkbox } from '~/shared/ui/checkbox'
import {
  Dialog, DialogClose, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { FailureNote } from '~/shared/ui/failure-note'
import { OptionSelect } from '~/shared/ui/option-select'
import { RowsSkeleton, Skeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'

import { buildDomainFilters, hasSelectedCookies } from './cookie-dialog-model'
import { DomainChecklist, FingerprintSummaryCard } from './CookieDialogParts'

type LoadState =
  | { status: 'loading' }
  | { status: 'error'; error: unknown }
  | { status: 'ready'; data: CookieExportPreview }

type ExportBusy = 'copy-info' | 'copy-export' | 'save' | null

function CookieExportLoading() {
  return (
    <div role="status" aria-busy="true" aria-label={t('Loading browser cookies')} className="flex flex-col gap-3">
      <div className="flex items-center justify-between gap-3">
        <Skeleton className="h-3.5 w-24" />
        <Skeleton shape="control" className="h-7 w-40" />
      </div>
      <div className="overflow-hidden rounded-md border border-border/60 py-1">
        <RowsSkeleton rows={4} size="picker" decorative />
      </div>
    </div>
  )
}

function useCookieExportLoader(profileId: string, open: boolean) {
  const [loadId, setLoadId] = useState(0)
  const [state, setState] = useState<LoadState>({ status: 'loading' })
  const [wasOpen, setWasOpen] = useState(false)
  const tokenRef = useRef<string | null>(null)

  if (open && !wasOpen) {
    setWasOpen(true)
    setState({ status: 'loading' })
  } else if (!open && wasOpen) {
    setWasOpen(false)
  }

  useEffect(() => {
    if (!open) return
    let live = true
    api.prepareCookieExport(profileId).then(
      data => {
        if (!live) {
          void api.discardCookieSession(data.token).catch(() => {})
          return
        }
        tokenRef.current = data.token
        setState({ status: 'ready', data })
      },
      (error: unknown) => { if (live) setState({ status: 'error', error }) },
    )
    return () => {
      live = false
      const tok = tokenRef.current
      tokenRef.current = null
      if (tok) void api.discardCookieSession(tok).catch(() => {})
    }
  }, [open, profileId, loadId])

  const retry = () => {
    setState({ status: 'loading' })
    setLoadId(n => n + 1)
  }

  return { state, retry }
}

export function CookieExportDialog({ profileId, open, onClose }: {
  profileId: string
  open: boolean
  onClose: () => void
}) {
  const { state, retry } = useCookieExportLoader(profileId, open)
  const [format, setFormat] = useState<CookieExportFormat>('bundle')
  const [includeSnapshot, setIncludeSnapshot] = useState(true)
  const [deselected, setDeselected] = useState<ReadonlySet<string>>(() => new Set())
  const [includeOmitted, setIncludeOmitted] = useState(true)
  const [busy, setBusy] = useState<ExportBusy>(null)
  const [actionError, setActionError] = useState<unknown>(null)
  const [lastToken, setLastToken] = useState<string | null>(null)

  const data = state.status === 'ready' ? state.data : null
  if (data && data.token !== lastToken) {
    setLastToken(data.token)
    setDeselected(new Set())
    setIncludeOmitted(true)
    setActionError(null)
  }

  const domains = data?.domains ?? []
  const omittedDomains = data?.omittedDomains ?? 0
  const { selectedDomains, excludedDomains } = buildDomainFilters(domains, deselected, includeOmitted, omittedDomains)
  const hasCookies = hasSelectedCookies(domains, deselected, includeOmitted, omittedDomains)
  const canExportPayload = data !== null && (hasCookies || (format === 'bundle' && includeSnapshot))

  const toggle = (domain: string, checked: boolean) => {
    setDeselected(prev => {
      const next = new Set(prev)
      if (checked) next.delete(domain)
      else next.add(domain)
      return next
    })
  }

  const runAction = <T,>(kind: Exclude<ExportBusy, null>, work: () => Promise<T>, done: (v: T) => void) => {
    if (busy !== null) return
    setBusy(kind)
    setActionError(null)
    work().then(done, setActionError).finally(() => setBusy(null))
  }

  const copyInfo = () => runAction(
    'copy-info',
    () => api.copyBrowserExport(profileId, null, null, null, null, true),
    () => showToast(t('Browser & device info copied')),
  )

  const copyExport = () => {
    if (!data || !canExportPayload) return
    runAction(
      'copy-export',
      () => api.copyBrowserExport(profileId, data.token, format, selectedDomains, excludedDomains, includeSnapshot),
      n => showToast(t('{n} cookies copied (clears in 60s)', { n })),
    )
  }

  const saveExport = () => {
    if (!data || !canExportPayload) return
    runAction(
      'save',
      () => api.saveCookieExport(
        profileId, data.token, format, selectedDomains, excludedDomains, includeSnapshot,
        t('Cookies sign in to accounts: keep the file to yourself'),
      ),
      n => {
        if (n === null) return
        showToast(t('{n} cookies saved', { n }))
        onClose()
      },
    )
  }

  return (
    <Dialog open={open} onOpenChange={o => { if (!o && busy === null) onClose() }}>
      <DialogPopup className="max-w-dialog-md dialog-h-lg">
        <DialogHeader>
          <DialogTitle>{t('Export cookies')}</DialogTitle>
        </DialogHeader>
        <DialogPanel>
          {state.status === 'loading' ? (
            <CookieExportLoading />
          ) : state.status === 'error' ? (
            <div className="flex items-center justify-between gap-3 py-2">
              <FailureNote error={state.error} />
              <InlineButton tone="muted" onClick={retry}>{t('Retry')}</InlineButton>
            </div>
          ) : data ? (
            <ExportDialogBody
              data={data}
              format={format}
              includeSnapshot={includeSnapshot}
              deselected={deselected}
              includeOmitted={includeOmitted}
              disabled={busy !== null}
              onFormatChange={setFormat}
              onIncludeSnapshotChange={setIncludeSnapshot}
              onToggle={toggle}
              onSelectAll={() => { setDeselected(new Set()); setIncludeOmitted(true) }}
              onSelectNone={() => { setDeselected(new Set(data.domains.map(d => d.domain))); setIncludeOmitted(false) }}
            />
          ) : null}
          {actionError ? <FailureNote error={actionError} /> : null}
        </DialogPanel>
        <ExportDialogFooter
          hasData={data !== null}
          canExportPayload={canExportPayload}
          busy={busy}
          onCopyInfo={copyInfo}
          onCopyExport={copyExport}
          onSave={saveExport}
        />
      </DialogPopup>
    </Dialog>
  )
}

function ExportDialogFooter({ hasData, canExportPayload, busy, onCopyInfo, onCopyExport, onSave }: {
  hasData: boolean
  canExportPayload: boolean
  busy: ExportBusy
  onCopyInfo: () => void
  onCopyExport: () => void
  onSave: () => void
}) {
  return (
    <DialogFooter className="flex-wrap justify-between gap-2">
      <Button variant="outline" size="sm" disabled={!hasData || busy !== null} onClick={onCopyInfo}>
        {busy === 'copy-info' ? <Spinner /> : <CopyIcon aria-hidden />}
        {t('Copy browser & device')}
      </Button>
      <div className="flex items-center gap-2">
        <DialogClose render={<Button variant="ghost" disabled={busy !== null} />}>{t('Cancel')}</DialogClose>
        <Button variant="outline" disabled={!canExportPayload || busy !== null} onClick={onCopyExport}>
          {busy === 'copy-export' ? <Spinner /> : <CopyIcon aria-hidden />}
          {t('Copy export')}
        </Button>
        <Button disabled={!canExportPayload || busy !== null} onClick={onSave}>
          {busy === 'save' ? <Spinner /> : <DownloadIcon aria-hidden />}
          {t('Save to file…')}
        </Button>
      </div>
    </DialogFooter>
  )
}

function ExportDialogBody({
  data, format, includeSnapshot, deselected, includeOmitted, disabled,
  onFormatChange, onIncludeSnapshotChange, onToggle, onSelectAll, onSelectNone,
}: {
  data: CookieExportPreview
  format: CookieExportFormat
  includeSnapshot: boolean
  deselected: ReadonlySet<string>
  includeOmitted: boolean
  disabled: boolean
  onFormatChange: (format: CookieExportFormat) => void
  onIncludeSnapshotChange: (include: boolean) => void
  onToggle: (domain: string, checked: boolean) => void
  onSelectAll: () => void
  onSelectNone: () => void
}) {
  return (
    <div className="space-y-4">
      <div className="space-y-2">
        <div className="flex items-center justify-between gap-3">
          <span className="text-xs font-medium text-foreground">{t('Format')}</span>
          <OptionSelect
            label={t('Format')}
            className="w-72"
            value={format}
            disabled={disabled}
            options={[
              { value: 'bundle', label: t('Session bundle (cookies + browser & device)') },
              { value: 'json', label: 'JSON' },
              { value: 'netscape', label: 'cookies.txt' },
            ]}
            onChange={onFormatChange}
          />
        </div>
        {format === 'bundle' ? (
          <label className="flex cursor-pointer items-center gap-2 text-xs text-foreground">
            <Checkbox checked={includeSnapshot} disabled={disabled}
              onCheckedChange={next => onIncludeSnapshotChange(Boolean(next))} />
            <span>{t('Include browser & device data')}</span>
          </label>
        ) : null}
      </div>

      {data.domains.length > 0 ? (
        <DomainChecklist
          domains={data.domains}
          deselected={deselected}
          omittedDomains={data.omittedDomains}
          includeOmitted={includeOmitted}
          disabled={disabled}
          onToggle={onToggle}
          onSelectAll={onSelectAll}
          onSelectNone={onSelectNone}
        />
      ) : (
        <p className="rounded-md border border-border/60 bg-field px-3 py-3 text-center text-xs text-muted-foreground">
          {t('No cookies stored in this browser yet.')}
        </p>
      )}

      <FingerprintSummaryCard snapshot={data.snapshot} />
    </div>
  )
}
