/* Quiet Carbon status strip shown exclusively on Windows for non-blocking
   WSL2 / nested KVM notices (`remote_only` on Win10 / ARM64 / BIOS / AMD VBS,
   missing `/dev/fuse`, or delayed `checking` > 1500 ms). Blocking setup and
   lock states render as a centered Carbon card inside `StartGate`. */
import { useEffect, useState } from 'react'
import { ChevronDownIcon, ChevronRightIcon } from 'lucide-react'

import { api, errorMessage } from '~/shared/api'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { Button, InlineButton } from '~/shared/ui/button'
import { CommandBlock } from '~/shared/ui/code'
import { CopyButton } from '~/shared/ui/copy-button'
import { Dot } from '~/shared/ui/dot'
import { Spinner } from '~/shared/ui/spinner'
import {
  getWinEngineEventSeq,
  isWinEngineRunnable,
  publishWinEngineReadinessIfUnchanged,
  useWinEngineReadiness,
} from '~/shared/win-engine-store'

import { WinDiagnosticDetails } from './WinEngineCard'
import { buildWinDiagnosticRows, describeWinReadiness } from './win-engine-diagnostics'
import { useWinEngineSync } from './win-engine-sync'

const CHECKING_BANNER_DELAY_MS = 1500

function CheckingStrip({ rescue = false, topBar = false }: { rescue?: boolean; topBar?: boolean }) {
  const drag = topBar ? '' : undefined
  return (
    <div
      data-win-engine-banner
      data-rescue-inset={rescue ? '' : undefined}
      data-tauri-drag-region={drag}
      role="status"
      className={cn(
        'flex items-center gap-2 border-b border-border/60 bg-card px-4 py-2 text-xs text-muted-foreground animate-fade-in motion-reduce:animate-none',
        rescue && 'min-h-(--workspace-topbar-height)',
      )}
    >
      <Spinner size="xs" aria-hidden />
      <span data-tauri-drag-region={drag} className="shrink-0 font-medium text-foreground">{t('Starting WSL2 engine…')}</span>
      <span data-tauri-drag-region={drag} className="hidden min-w-0 truncate sm:inline">
        {t('First-time setup or WSL2 startup can take up to 30 seconds.')}
      </span>
    </div>
  )
}

export function WinEngineBanner({ rescue = false, topBar = false }: { rescue?: boolean; topBar?: boolean } = {}) {
  useWinEngineSync()
  const readiness = useWinEngineReadiness()
  const [busy, setBusy] = useState(false)
  const [retryError, setRetryError] = useState<string | null>(null)
  const [prevReadiness, setPrevReadiness] = useState(readiness)
  if (prevReadiness !== readiness) {
    setPrevReadiness(readiness)
    setRetryError(null)
  }
  const [detailsOpen, setDetailsOpen] = useState(false)
  const isChecking = readiness?.state === 'checking'
  const [checkingVisible, setCheckingVisible] = useState(false)

  useEffect(() => {
    if (!isChecking) return
    const timer = window.setTimeout(() => setCheckingVisible(true), CHECKING_BANNER_DELAY_MS)
    return () => {
      window.clearTimeout(timer)
      setCheckingVisible(false)
    }
  }, [isChecking])

  if (!readiness || readiness.state === 'not_applicable') return null
  if (readiness.state === 'checking') return checkingVisible ? <CheckingStrip rescue={rescue} topBar={topBar} /> : null
  if (!isWinEngineRunnable(readiness)) return null

  const copy = describeWinReadiness(readiness)
  if (!copy) return null
  const rows = buildWinDiagnosticRows(readiness)
  const dotTone = copy.variant === 'error' ? 'broken' : 'attention'
  const disclosureLabel = copy.fixCommand || copy.canRetry ? t('How to fix') : t('Details')

  async function retry() {
    setBusy(true)
    setRetryError(null)
    const evSeq = getWinEngineEventSeq()
    try {
      publishWinEngineReadinessIfUnchanged(await api.winEngineSetup(), evSeq)
    } catch (err: unknown) {
      setRetryError(errorMessage(err))
      setDetailsOpen(true)
    } finally {
      setBusy(false)
    }
  }

  const drag = topBar ? '' : undefined

  return (
    <div data-win-engine-banner className="animate-fade-in motion-reduce:animate-none">
      <div
        data-rescue-inset={rescue ? '' : undefined}
        data-tauri-drag-region={drag}
        role={copy.variant === 'error' ? 'alert' : 'status'}
        className={cn(
          'flex items-center justify-between gap-3 border-b border-border/60 bg-card px-4 py-2 text-xs',
          rescue && 'min-h-(--workspace-topbar-height)',
        )}
      >
        <div data-tauri-drag-region={drag} className="flex min-w-0 flex-1 items-center gap-2">
          <Dot size="xs" tone={dotTone} />
          <span data-tauri-drag-region={drag} className="shrink-0 font-medium text-foreground">{copy.title}</span>
          <span data-tauri-drag-region={drag} className="hidden min-w-0 truncate text-muted-foreground sm:inline">{copy.description}</span>
        </div>
        <div className="flex shrink-0 items-center gap-2">
          <InlineButton
            tone="quiet"
            className="text-xs"
            aria-expanded={detailsOpen}
            onClick={() => setDetailsOpen(open => !open)}
          >
            <span>{disclosureLabel}</span>
            {detailsOpen
              ? <ChevronDownIcon className="size-3" aria-hidden />
              : <ChevronRightIcon className="size-3" aria-hidden />}
          </InlineButton>
          {copy.canRetry ? (
            <Button size="xs" variant="outline" disabled={busy} onClick={() => { void retry() }}>
              {busy ? t('Checking…') : copy.retryLabel}
            </Button>
          ) : null}
        </div>
      </div>

      {detailsOpen ? (
        <div className="space-y-2.5 border-b border-border/60 bg-muted/40 px-4 py-2.5 text-xs">
          <p className="leading-relaxed text-muted-foreground">{copy.description}</p>
          {retryError ? (
            <p role="alert" className="text-destructive-foreground">{retryError}</p>
          ) : null}
          {copy.fixCommand ? (
            <CommandBlock
              command={copy.fixCommand}
              action={<CopyButton text={copy.fixCommand} label={t('Copy command')} />}
            />
          ) : null}
          {rows.length > 0 ? <WinDiagnosticDetails rows={rows} /> : null}
        </div>
      ) : null}
    </div>
  )
}
