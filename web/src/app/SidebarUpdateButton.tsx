/* T3 Code / Orca-inspired in-app update control for the sidebar footer.
   Quietly hidden when up-to-date or dismissed; surfaces a compact Carbon row
   for available (with hover/click summary popover), downloading (slim 2 px
   progress bar + cancel), verifying, 1-click «Restart to update» (running VMs
   stay alive), and inline retry on failure. */
import { useState } from 'react'
import {
  AlertCircleIcon, ArrowUpCircleIcon, ExternalLinkIcon, RotateCwIcon, XIcon,
} from 'lucide-react'

import { api, errorMessage } from '~/shared/api'
import { appUpdateProgressError, useAppUpdate } from '~/shared/app-update-store'
import { isSafeAppReleaseUrl } from '~/shared/app-update-url'
import { t } from '~/shared/i18n'

import { Button, IconButton, InlineButton } from '~/shared/ui/button'
import { Dot } from '~/shared/ui/dot'
import { showError } from '~/shared/ui/error-toast'
import { Popover, PopoverPopup, PopoverTitle, PopoverTrigger } from '~/shared/ui/popover'
import { SidebarMenuButton } from '~/shared/ui/sidebar'
import { Spinner } from '~/shared/ui/spinner'
import { Tooltip, TooltipPopup, TooltipTrigger } from '~/shared/ui/tooltip'
import { VisibleText } from '~/shared/ui/visible-text'
import { Hint } from '~/shared/ui/hint'
import { sizeText } from '~/shared/format'

function percentOf(done: number, total: number): number {
  if (total <= 0) return 0
  return Math.max(0, Math.min(100, Math.round((done / total) * 100)))
}

function openSafeRelease(url: string, openFn?: (url: string) => Promise<void>) {
  const open = openFn ?? api.openAppReleaseUrl
  open(url).catch((e: unknown) => showError(e))
}

function DownloadingRow({
  version, done, total, onCancel,
}: {
  version: string
  done: number
  total: number
  onCancel: () => void
}) {
  const pct = percentOf(done, total)
  return (
    <div data-sidebar-update="downloading" className="flex flex-col gap-1.5 px-2 py-1.5">
      <div className="flex items-center gap-1.5 text-xs text-sidebar-foreground">
        <span className="min-w-0 flex-1 truncate">
          {t('Downloading v{version}', { version })}
        </span>
        <span className="shrink-0 font-mono text-2xs text-sidebar-muted-foreground tabular-nums">
          {pct}%
        </span>
        <IconButton size="icon-xs" variant="ghost-muted" label={t('Cancel download')}
          hint={t('Stop downloading; you can start again later')} onClick={onCancel}>
          <XIcon aria-hidden />
        </IconButton>
      </div>
      <div
        role="progressbar"
        aria-label={t('Downloading v{version}', { version })}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={pct}
        className="h-0.5 w-full overflow-hidden rounded-xs bg-sidebar-border"
      >
        <div
          className="h-full w-full origin-left bg-foreground transition-transform duration-popup ease-out motion-reduce:transition-none"
          style={{ transform: `scaleX(${pct / 100})` }}
        />
      </div>
    </div>
  )
}

function AvailableUpdatePopover({
  version,
  notes,
  downloadBytes,
  releaseUrl,
  canInstall,
  onDownload,
  onDismiss,
  openRelease,
}: {
  version: string
  notes?: string
  downloadBytes?: number
  releaseUrl: string
  canInstall: boolean
  onDownload: () => void
  onDismiss: () => void
  openRelease?: (url: string) => Promise<void>
}) {
  const [open, setOpen] = useState(false)
  const safeUrl = isSafeAppReleaseUrl(releaseUrl)
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <Hint side="right" text={t('A newer anclav is ready: click to see what changed and download it')}>
        <PopoverTrigger render={<SidebarMenuButton data-sidebar-update="available" data-keep-menu />}>
          <ArrowUpCircleIcon aria-hidden />
          <span className="min-w-0 flex-1 truncate">{t('Update available')}</span>
          <span className="shrink-0 font-mono text-2xs text-sidebar-muted-foreground">v{version}</span>
          <Dot tone="attention" aria-hidden className="shrink-0" />
        </PopoverTrigger>
      </Hint>
      <PopoverPopup side="right" align="end" width="sm" padding="compact" sideOffset={8}>
        <div className="flex flex-col gap-2.5">
          <div className="flex items-baseline justify-between gap-2">
            <PopoverTitle>anclav v{version}</PopoverTitle>
            {downloadBytes ? (
              <span className="font-mono text-2xs text-muted-foreground tabular-nums">
                {sizeText(downloadBytes)}
              </span>
            ) : null}
          </div>
          <p className="text-xs leading-relaxed text-muted-foreground">
            {notes ? <VisibleText text={notes} /> : t('A newer version of anclav is ready. Running machines stay running when you restart.')}
          </p>
          <div className="flex items-center gap-2 pt-0.5">
            {canInstall ? (
              <Button size="xs" className="flex-1" onClick={() => { setOpen(false); onDownload() }}>
                {t('Download update')}
              </Button>
            ) : safeUrl ? (
              <Button size="xs" className="flex-1" onClick={() => { setOpen(false); openSafeRelease(releaseUrl, openRelease) }}>
                {t('View release on GitHub')}
                <ExternalLinkIcon className="size-3" aria-hidden />
              </Button>
            ) : null}
            <Hint text={t('Hide it until a newer version comes out')}>
              <Button size="xs" variant="ghost" onClick={() => { setOpen(false); onDismiss() }}>
                {t('Later')}
              </Button>
            </Hint>
          </div>
          {canInstall && safeUrl ? (
            <div className="flex items-center justify-between border-t border-border/60 pt-2 text-2xs text-muted-foreground">
              <span>{t('Running machines stay running.')}</span>
              <InlineButton
                tone="link"
                render={<a href={releaseUrl} rel="noopener noreferrer" />}
                onClick={event => { event.preventDefault(); openSafeRelease(releaseUrl, openRelease) }}
              >
                {t('Release notes')}
                <ExternalLinkIcon className="size-2.5" aria-hidden />
              </InlineButton>
            </div>
          ) : null}
        </div>
      </PopoverPopup>
    </Popover>
  )
}

export function SidebarUpdateButton({
  openRelease,
}: {
  /** Override for deterministic unit tests; defaults to `api.openAppReleaseUrl`. */
  openRelease?: (url: string) => Promise<void>
} = {}) {
  const {
    check, progress, installing, error, latestVersion, dismissed,
    download, cancel, install, dismiss, clearFailure,
  } = useAppUpdate()

  if (progress.state === 'downloading') {
    return (
      <DownloadingRow
        version={progress.version}
        done={progress.done}
        total={progress.total}
        onCancel={() => { void cancel() }}
      />
    )
  }

  if (progress.state === 'verifying') {
    return (
      <div data-sidebar-update="verifying" className="flex items-center gap-2 px-2 py-1.5 text-xs text-sidebar-muted-foreground">
        <Spinner size="xs" />
        <Hint text={t('Checking the download is genuine before it installs')}>
          <span className="min-w-0 flex-1 truncate">{t('Verifying update…')}</span>
        </Hint>
      </div>
    )
  }

  if (progress.state === 'ready') {
    return (
      <Tooltip>
        <TooltipTrigger render={
          <SidebarMenuButton
            data-sidebar-update="ready"
            isActive
            disabled={installing}
            onClick={() => { void install() }}
          />
        }>
          {installing ? <Spinner size="xs" /> : <RotateCwIcon aria-hidden />}
          <span className="min-w-0 flex-1 truncate font-medium">{t('Restart to update')}</span>
          <span className="shrink-0 font-mono text-2xs text-muted-foreground">v{progress.version}</span>
        </TooltipTrigger>
        <TooltipPopup side="right">{t('Running machines stay running.')}</TooltipPopup>
      </Tooltip>
    )
  }

  const failure = appUpdateProgressError(progress) ?? error
  if (progress.state === 'failed' || (failure !== null && latestVersion !== null)) {
    return (
      <div data-sidebar-update="failed" className="flex items-center gap-1.5 px-2 py-1.5 text-xs">
        <AlertCircleIcon aria-hidden className="size-3.5 shrink-0 text-destructive-foreground" />
        <Hint text={errorMessage(failure)}>
          <span tabIndex={0} className="min-w-0 flex-1 truncate rounded-xs text-destructive-foreground outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring">
            {t('Update failed')}
          </span>
        </Hint>
        <InlineButton onClick={() => { void download() }}>{t('Retry')}</InlineButton>
        <IconButton size="icon-xs" variant="ghost-muted" label={t('Dismiss')} hint={t('Hide this error')} onClick={clearFailure}>
          <XIcon aria-hidden />
        </IconButton>
      </div>
    )
  }

  if (!check?.updateAvailable || !latestVersion || dismissed) return null

  return (
    <AvailableUpdatePopover
      version={latestVersion}
      notes={check.notes}
      downloadBytes={check.downloadBytes}
      releaseUrl={check.releaseUrl}
      canInstall={Boolean(check.canInstall)}
      onDownload={() => { void download() }}
      onDismiss={() => dismiss(latestVersion)}
      openRelease={openRelease}
    />
  )
}

/** Compact icon indicator for the folded sidebar rail (`SidebarRail`). */
export function SidebarUpdateRailButton({ onUnfold }: { onUnfold: () => void }) {
  const { check, progress, installing, latestVersion, dismissed, install } = useAppUpdate()
  if (progress.state === 'downloading' || progress.state === 'verifying') {
    const label = progress.state === 'downloading'
      ? `${t('Downloading v{version}', { version: progress.version })} (${percentOf(progress.done, progress.total)}%)`
      : t('Verifying update…')
    return (
      <Tooltip>
        <TooltipTrigger render={
          <SidebarMenuButton size="icon" aria-label={label} onClick={onUnfold} />
        }>
          <Spinner size="xs" />
        </TooltipTrigger>
        <TooltipPopup side="right" hint={t('Click to expand the sidebar for details')}>{label}</TooltipPopup>
      </Tooltip>
    )
  }
  if (progress.state === 'ready') {
    return (
      <Tooltip>
        <TooltipTrigger render={
          <SidebarMenuButton
            size="icon"
            isActive
            disabled={installing}
            aria-label={t('Restart to update')}
            onClick={() => { void install() }}
          />
        }>
          <RotateCwIcon aria-hidden />
        </TooltipTrigger>
        <TooltipPopup side="right" hint={t('Running machines stay running.')}>{t('Restart to update')} (v{progress.version})</TooltipPopup>
      </Tooltip>
    )
  }
  if (!check?.updateAvailable || !latestVersion || dismissed) return null
  return (
    <Tooltip>
      <TooltipTrigger render={
        <SidebarMenuButton size="icon" aria-label={`${t('Update available')} (v${latestVersion})`} onClick={onUnfold} />
      }>
        <span className="relative inline-flex items-center justify-center">
          <ArrowUpCircleIcon aria-hidden />
          <Dot tone="attention" aria-hidden className="absolute -top-0.5 -right-0.5" />
        </span>
      </TooltipTrigger>
      <TooltipPopup side="right" hint={t('Click to expand the sidebar for details')}>{t('Update available')} (v{latestVersion})</TooltipPopup>
    </Tooltip>
  )
}
