/* Quiet Carbon UI components for Windows WSL2 readiness:
   - `WinDiagnosticDetails`: expandable 1- or 2-column system check grid shared
     by both the non-blocking strip (`WinEngineBanner`) and the centered
     blocking setup / unlock screen (`WinEngineBlockingScreen`).
   - `WinEngineBlockingScreen`: full-workspace centered Carbon card rendered by
     `StartGate` for blocking states (`wsl_not_installed`, `reboot_required`,
     `wsl_update_required`, `engine_not_imported`, `insecure_interop`,
     `engine_error`, `locked`) so users never see broken skeleton cards or
     sidebar errors underneath. */
import { useState } from 'react'
import { ChevronDownIcon, ChevronRightIcon } from 'lucide-react'

import { api, errorMessage } from '~/shared/api'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { Button, InlineButton } from '~/shared/ui/button'
import { CommandBlock } from '~/shared/ui/code'
import { CopyButton } from '~/shared/ui/copy-button'
import { Dot } from '~/shared/ui/dot'
import { Panel } from '~/shared/ui/panel'
import { Spinner } from '~/shared/ui/spinner'
import { Wordmark } from '~/shared/ui/wordmark'
import type { WslReadiness } from '~/shared/win-bridge'
import { getWinEngineEventSeq, publishWinEngineReadinessIfUnchanged } from '~/shared/win-engine-store'

import { buildWinDiagnosticRows, describeWinReadiness, type WinDiagnosticRow } from './win-engine-diagnostics'

export function WinDiagnosticDetails({
  rows,
  columns = 2,
  className,
}: {
  rows: WinDiagnosticRow[]
  columns?: 1 | 2
  className?: string
}) {
  return (
    <div
      className={cn(
        'grid grid-cols-1 gap-x-4 gap-y-1.5 border-t border-border/60 pt-2.5 text-left text-xs',
        columns === 2 && 'sm:grid-cols-2',
        className,
      )}
    >
      {rows.map(row => (
        <div key={row.id} className="flex min-w-0 items-center justify-between gap-2">
          <span className="flex shrink-0 items-center gap-1.5 text-muted-foreground">
            <Dot size="xs" tone={row.tone} />
            <span>{row.label}</span>
          </span>
          <span title={row.value} className="min-w-0 truncate font-mono text-2xs text-foreground">
            {row.value}
          </span>
        </div>
      ))}
    </div>
  )
}

export function WinEngineBlockingScreen({ readiness }: { readiness: WslReadiness }) {
  const [busy, setBusy] = useState(false)
  const [retryError, setRetryError] = useState<string | null>(null)
  const [detailsOpen, setDetailsOpen] = useState(false)
  const [prevReadiness, setPrevReadiness] = useState(readiness)

  if (prevReadiness !== readiness) {
    setPrevReadiness(readiness)
    setRetryError(null)
  }

  const copy = describeWinReadiness(readiness)
  if (!copy) return null
  const rows = buildWinDiagnosticRows(readiness)
  const isLocked = readiness.state === 'locked'
    || (readiness.state === 'engine_error' && readiness.stage === 'locked')

  async function retry() {
    setBusy(true)
    setRetryError(null)
    const evSeq = getWinEngineEventSeq()
    try {
      publishWinEngineReadinessIfUnchanged(await api.winEngineSetup(), evSeq)
    } catch (err: unknown) {
      setRetryError(errorMessage(err))
    } finally {
      setBusy(false)
    }
  }

  return (
    <div
      data-start-screen
      data-win-engine-gate
      className="fixed inset-0 z-gate flex flex-col items-center overflow-y-auto bg-chrome px-6 pt-12 pb-8"
    >
      <div data-tauri-drag-region aria-hidden className="fixed inset-x-0 top-0 h-(--workspace-topbar-height)" />

      <div
        role={copy.variant === 'error' ? 'alert' : 'status'}
        className={cn(
          'my-auto w-full animate-enter motion-reduce:animate-none',
          isLocked ? 'max-w-sm' : 'max-w-dialog-md',
        )}
      >
        <header>
          <Wordmark />
          <h1 className="mt-4 text-2xl font-medium tracking-tight text-foreground">
            {copy.title}
          </h1>
          <p className="mt-1.5 text-sm leading-relaxed text-muted-foreground">
            {copy.description}
          </p>
        </header>

        {(copy.fixCommand || rows.length > 0) ? (
          <Panel flush className="mt-6">
            <div className="stage-panel-divided">
              {copy.fixCommand ? (
                <div className="p-4">
                  <CommandBlock
                    className="bg-field px-3 py-2"
                    command={copy.fixCommand}
                    action={<CopyButton text={copy.fixCommand} label={t('Copy command')} />}
                  />
                </div>
              ) : null}

              {rows.length > 0 ? (
                <div className="px-4 py-3">
                  <InlineButton
                    tone="quiet"
                    className="text-xs"
                    aria-expanded={detailsOpen}
                    onClick={() => setDetailsOpen(open => !open)}
                  >
                    {detailsOpen
                      ? <ChevronDownIcon className="size-3.5" aria-hidden />
                      : <ChevronRightIcon className="size-3.5" aria-hidden />}
                    <span>{detailsOpen ? t('Hide system check details') : t('System check details')}</span>
                  </InlineButton>
                  {detailsOpen ? (
                    <WinDiagnosticDetails rows={rows} columns={1} className="mt-3" />
                  ) : null}
                </div>
              ) : null}
            </div>
          </Panel>
        ) : null}

        {retryError ? (
          <p role="alert" className="mt-3 text-xs text-destructive-foreground">{retryError}</p>
        ) : null}

        {copy.canRetry ? (
          <div className="mt-6 flex items-center gap-3">
            <Button variant="default" disabled={busy} onClick={() => { void retry() }}>
              {busy ? <Spinner aria-hidden /> : null}
              {busy ? t('Checking…') : copy.retryLabel}
            </Button>
          </div>
        ) : null}
      </div>
    </div>
  )
}
