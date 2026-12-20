/* Strictly opt-in 1-click import of local host provider/endpoint configs
   (OpenCode, Claude, Codex, Kimi) into ONE chosen profile's vault. Only scans
   when opened; previews are strictly redacted (raw keys never cross IPC). */
import { useEffect, useState } from 'react'
import { DownloadIcon, KeyRoundIcon, ShieldCheckIcon } from 'lucide-react'

import { api, type DiscoveredHostConfig, type HarnessesView } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { desktopPlatform } from '~/shared/lib/platform'
import { Badge } from '~/shared/ui/badge'
import { Button, InlineButton } from '~/shared/ui/button'
import { Checkbox } from '~/shared/ui/checkbox'
import {
  Dialog, DialogClose, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { FailureNote } from '~/shared/ui/failure-note'
import { SettingsRowsSkeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

function sourceLabel(source: string): string {
  switch (source) {
    case 'opencode': return 'opencode.json'
    case 'opencode.json': return 'opencode.json'
    case 'opencode.db': return 'opencode.db'
    case 'OpenCode (opencode.db)': return 'opencode.db'
    case 'OpenCode (auth.json)': return 'auth.json'
    case 'claude':
    case '~/.claude.json':
      return desktopPlatform() === 'windows' ? '%USERPROFILE%\\.claude.json' : '~/.claude.json'
    case 'cli-config.json': return 'cli-config.json'
    case 'codex': return 'Codex'
    case 'kimi': return 'Kimi'
    default: {
      const m = /\(([^)]+)\)$/.exec(source)
      return m ? m[1] : source
    }
  }
}

function destinationLabel(item: DiscoveredHostConfig): string {
  switch (item.destination) {
    case 'provider-key': return t('Provider key')
    case 'own-model': return t('Own model')
    case 'secret-variable': return t('Secret variable')
    default: return item.kind ? t('Own model') : t('Secret variable')
  }
}

type ScanState =
  | { status: 'loading' }
  | { status: 'error'; error: unknown }
  | { status: 'ready'; items: DiscoveredHostConfig[] }

export function ImportHostConfigsDialog({
  profileId, harnessId, harnessTitle, open, onClose, onImported,
}: {
  profileId: string
  harnessId?: string
  harnessTitle?: string
  open: boolean
  onClose: () => void
  onImported: (view: HarnessesView) => void
}) {
  const [scanId, setScanId] = useState(0)
  const [scanState, setScanState] = useState<ScanState>({ status: 'loading' })
  const [deselected, setDeselected] = useState<ReadonlySet<string>>(() => new Set())
  const [importing, setImporting] = useState(false)
  const [importError, setImportError] = useState<unknown>(null)

  useEffect(() => {
    if (!open) return
    let live = true
    api.discoverHostProviderConfigs(harnessId).then(
      found => {
        if (!live) return
        const filtered = harnessId ? found.filter(item => !item.harness || item.harness === harnessId) : found
        setScanState({ status: 'ready', items: filtered })
      },
      (error: unknown) => { if (live) setScanState({ status: 'error', error }) },
    )
    return () => { live = false }
  }, [open, scanId, harnessId])

  const retry = () => {
    setScanState({ status: 'loading' })
    setDeselected(new Set())
    setImportError(null)
    setScanId(n => n + 1)
  }

  const items = scanState.status === 'ready' ? scanState.items : null
  const selectedIds = items ? items.filter(i => !deselected.has(i.id)).map(i => i.id) : []

  const toggle = (id: string, checked: boolean) => {
    setDeselected(prev => {
      const next = new Set(prev)
      if (checked) next.delete(id)
      else next.add(id)
      return next
    })
  }

  const doImport = () => {
    if (importing || selectedIds.length === 0) return
    setImporting(true)
    setImportError(null)
    api.importHostProviderConfigs(profileId, selectedIds)
      .then(result => {
        onImported(result.view)
        if (result.imported > 0) {
          showToast(tn(result.imported, {
            one: 'Imported {n} provider config into this profile',
            other: 'Imported {n} provider configs into this profile',
          }))
        }
        onClose()
      }, setImportError)
      .finally(() => setImporting(false))
  }

  return (
    <Dialog open={open} onOpenChange={o => { if (!o && !importing) onClose() }}>
      <DialogPopup className="max-w-dialog-md dialog-h-lg">
        <DialogHeader>
          <DialogTitle>
            {harnessTitle
              ? t('Import from {name} on this computer', { name: harnessTitle })
              : t('Import from this computer')}
          </DialogTitle>
        </DialogHeader>
        <DialogPanel>
          <div role="note" className="flex items-start gap-2 rounded-md border border-border/60 bg-field px-3 py-2 text-xs text-muted-foreground">
            <ShieldCheckIcon aria-hidden className="mt-0.5 size-3.5 shrink-0 text-muted-foreground" />
            <span>
              {t("Copies only what you select into this profile's vault. Nothing on this computer is linked or shared across profiles.")}
            </span>
          </div>
          <ScanResultsBody
            scanState={scanState}
            harnessTitle={harnessTitle}
            deselected={deselected}
            importing={importing}
            onRetry={retry}
            onToggle={toggle}
          />
          {importError ? <FailureNote error={importError} /> : null}
        </DialogPanel>
        <DialogFooter>
          <DialogClose render={<Button variant="ghost" disabled={importing} />}>{t('Cancel')}</DialogClose>
          <Button disabled={scanState.status !== 'ready' || importing || selectedIds.length === 0} onClick={doImport}>
            {importing ? <Spinner /> : <DownloadIcon aria-hidden />}
            {t('Import selected')}
          </Button>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}

function ScanResultsBody({
  scanState, harnessTitle, deselected, importing, onRetry, onToggle,
}: {
  scanState: ScanState
  harnessTitle?: string
  deselected: ReadonlySet<string>
  importing: boolean
  onRetry: () => void
  onToggle: (id: string, checked: boolean) => void
}) {
  if (scanState.status === 'loading') {
    return (
      <div className="overflow-hidden rounded-xl stage-panel">
        <SettingsRowsSkeleton rows={3} description control="none" label={t('Scanning provider configs')} />
      </div>
    )
  }
  if (scanState.status === 'error') {
    return (
      <div className="flex items-center justify-between gap-3 py-2">
        <FailureNote error={scanState.error} />
        <InlineButton tone="muted" onClick={onRetry}>{t('Retry')}</InlineButton>
      </div>
    )
  }
  if (scanState.items.length === 0) {
    return (
      <p className="py-4 text-center text-xs text-muted-foreground">
        {harnessTitle
          ? t('No saved {name} API keys or custom models found on this computer.', { name: harnessTitle })
          : t('No custom provider configs found on this computer.')}
      </p>
    )
  }
  return (
    <div className="overflow-hidden rounded-xl stage-panel stage-panel-divided">
      {scanState.items.map(item => (
        <DiscoveredConfigRow key={item.id} item={item} checked={!deselected.has(item.id)}
          disabled={importing} onCheckedChange={c => onToggle(item.id, c)} />
      ))}
    </div>
  )
}

function DiscoveredConfigRow({ item, checked, disabled, onCheckedChange }: {
  item: DiscoveredHostConfig
  checked: boolean
  disabled: boolean
  onCheckedChange: (checked: boolean) => void
}) {
  return (
    <label className="flex cursor-pointer items-start gap-3 px-3 py-2.5 transition-colors hover:bg-accent/60">
      <Checkbox checked={checked} disabled={disabled} className="mt-0.5"
        onCheckedChange={next => onCheckedChange(Boolean(next))} />
      <div className="min-w-0 flex-1 space-y-1">
        <div className="flex flex-wrap items-center gap-1.5">
          <span className="truncate text-sm font-medium text-foreground">
            <VisibleText text={item.label} />
          </span>
          <Badge size="sm" variant="outline">{destinationLabel(item)}</Badge>
          <Badge size="sm" variant="quiet">{sourceLabel(item.source)}</Badge>
          {item.hasApiKey ? (
            <Badge size="sm" variant="secondary">
              <KeyRoundIcon aria-hidden />
              {t('API key')}
            </Badge>
          ) : null}
          {item.hints.map(hint => (
            <Badge key={hint} size="sm" variant="quiet">
              <VisibleText text={hint} />
            </Badge>
          ))}
        </div>
        {item.baseUrl ? (
          <div className="truncate font-mono text-2xs text-muted-foreground">
            <VisibleText text={item.baseUrl} />
          </div>
        ) : null}
        {item.models.length > 0 ? (
          <div className="truncate font-mono text-2xs text-placeholder">
            <VisibleText text={item.models.slice(0, 4).join(', ')} />
            {item.models.length > 4 ? ` +${item.models.length - 4}` : null}
          </div>
        ) : null}
      </div>
    </label>
  )
}
