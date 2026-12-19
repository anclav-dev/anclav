/* Sidebar footer control for guest system image updates. Mirrors
   `SidebarUpdateButton` Carbon styling: hidden when up-to-date, on first run,
   or dismissed; shows a compact trigger + popover when a newer image ships,
   a slim 2 px progress bar + cancel during download, and inline retry on
   failure. Never downloads automatically. */
import { useState } from 'react'
import { AlertCircleIcon, HardDriveDownloadIcon, XIcon } from 'lucide-react'

import { errorMessage } from '~/shared/api'
import { t } from '~/shared/i18n'
import { useImageUpdate, type ImageUpdateStep } from '~/shared/image-update-store'

import { Button, IconButton, InlineButton } from '~/shared/ui/button'
import { Dot } from '~/shared/ui/dot'
import { Popover, PopoverPopup, PopoverTitle, PopoverTrigger } from '~/shared/ui/popover'
import { SidebarMenuButton } from '~/shared/ui/sidebar'
import { Spinner } from '~/shared/ui/spinner'
import { Tooltip, TooltipPopup, TooltipTrigger } from '~/shared/ui/tooltip'
import { Hint } from '~/shared/ui/hint'
import { sizeText } from '~/shared/format'

function percentOf(done: number, total: number): number {
  return total <= 0 ? 0 : Math.max(0, Math.min(100, Math.round((done / total) * 100)))
}

function DownloadingImageRow({ step, done, total, onCancel }: {
  step: ImageUpdateStep
  done: number
  total: number
  onCancel: () => void
}) {
  if (step === 'check' || step === 'import') {
    const label = step === 'check' ? t('Verifying image…') : t('Installing image…')
    return (
      <div data-sidebar-image-update={step} className="flex items-center gap-2 px-2 py-1.5 text-xs text-sidebar-muted-foreground">
        <Spinner size="xs" />
        <Hint text={t('Getting the new Linux system for your machines ready')}>
          <span className="min-w-0 flex-1 truncate">{label}</span>
        </Hint>
      </div>
    )
  }
  const pct = percentOf(done, total)
  return (
    <div data-sidebar-image-update="downloading" className="flex flex-col gap-1.5 px-2 py-1.5">
      <div className="flex items-center gap-1.5 text-xs text-sidebar-foreground">
        <Hint text={t('Downloading the new Linux system for your machines')}>
          <span className="min-w-0 flex-1 truncate">{t('Downloading image')}</span>
        </Hint>
        <span className="shrink-0 font-mono text-2xs text-sidebar-muted-foreground tabular-nums">{pct}%</span>
        <IconButton size="icon-xs" variant="ghost-muted" label={t('Cancel download')}
          hint={t('Stop downloading; you can start again later')} onClick={onCancel}>
          <XIcon aria-hidden />
        </IconButton>
      </div>
      <div
        role="progressbar" aria-label={t('Downloading image')} aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct}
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

function AvailableImagePopover({ bytes, onDownload, onDismiss }: {
  bytes: number | null
  onDownload: () => void
  onDismiss: () => void
}) {
  const [open, setOpen] = useState(false)
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <Hint side="right" text={t('A newer Linux system for your machines is ready to download')}>
        <PopoverTrigger render={<SidebarMenuButton data-sidebar-image-update="available" data-keep-menu />}>
          <HardDriveDownloadIcon aria-hidden />
          <span className="min-w-0 flex-1 truncate">{t('System image update')}</span>
          <Dot tone="attention" aria-hidden className="shrink-0" />
        </PopoverTrigger>
      </Hint>
      <PopoverPopup side="right" align="end" width="sm" padding="compact" sideOffset={8}>
        <div className="flex flex-col gap-2.5">
          <div className="flex items-baseline justify-between gap-2">
            <PopoverTitle>{t('System image update')}</PopoverTitle>
            {bytes ? <span className="font-mono text-2xs text-muted-foreground tabular-nums">{sizeText(bytes)}</span> : null}
          </div>
          <p className="text-xs leading-relaxed text-muted-foreground">
            {t('Restart a profile after updating to apply the new image. Your files, cookies, and settings stay intact.')}
          </p>
          <div className="flex items-center gap-2 pt-0.5">
            <Button size="xs" className="flex-1" onClick={() => { setOpen(false); onDownload() }}>
              {t('Download image')}
            </Button>
            <Hint text={t('Hide it until a newer version comes out')}>
              <Button size="xs" variant="ghost" onClick={() => { setOpen(false); onDismiss() }}>
                {t('Later')}
              </Button>
            </Hint>
          </div>
        </div>
      </PopoverPopup>
    </Popover>
  )
}

export function SidebarImageUpdateButton() {
  const { state, startDownload, cancelDownload, dismiss, clearFailure } = useImageUpdate()
  if (state.phase === 'downloading') {
    return (
      <DownloadingImageRow
        step={state.step} done={state.done} total={state.total}
        onCancel={() => { void cancelDownload() }}
      />
    )
  }
  if (state.phase === 'failed') {
    return (
      <div data-sidebar-image-update="failed" className="flex items-center gap-1.5 px-2 py-1.5 text-xs">
        <AlertCircleIcon aria-hidden className="size-3.5 shrink-0 text-destructive-foreground" />
        <Hint text={errorMessage(state.error)}>
          <span tabIndex={0} className="min-w-0 flex-1 truncate rounded-xs text-destructive-foreground outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring">
            {t('Image update failed')}
          </span>
        </Hint>
        <InlineButton onClick={() => { void startDownload() }}>{t('Retry')}</InlineButton>
        <IconButton size="icon-xs" variant="ghost-muted" label={t('Dismiss')} hint={t('Hide this error')} onClick={clearFailure}>
          <XIcon aria-hidden />
        </IconButton>
      </div>
    )
  }
  if (state.phase !== 'available' && state.phase !== 'cancelled') return null
  return <AvailableImagePopover bytes={state.bytes} onDownload={() => { void startDownload() }} onDismiss={dismiss} />
}

/** Compact icon indicator for the folded sidebar rail (`SidebarRail`). */
export function SidebarImageUpdateRailButton({ onUnfold }: { onUnfold: () => void }) {
  const { state } = useImageUpdate()
  if (state.phase === 'idle') return null
  const label = state.phase === 'downloading'
    ? (state.step === 'download' ? `${t('Downloading image')} (${percentOf(state.done, state.total)}%)`
      : state.step === 'check' ? t('Verifying image…') : t('Installing image…'))
    : state.phase === 'failed' ? t('Image update failed') : t('System image update')
  const icon = state.phase === 'downloading'
    ? <Spinner size="xs" />
    : state.phase === 'failed'
      ? <AlertCircleIcon aria-hidden className="text-destructive-foreground" />
      : (
        <span className="relative inline-flex items-center justify-center">
          <HardDriveDownloadIcon aria-hidden />
          <Dot tone="attention" aria-hidden className="absolute -top-0.5 -right-0.5" />
        </span>
      )
  return (
    <Tooltip>
      <TooltipTrigger render={<SidebarMenuButton size="icon" aria-label={label} onClick={onUnfold} />}>
        {icon}
      </TooltipTrigger>
      <TooltipPopup side="right" hint={t('Click to expand the sidebar for details')}>{label}</TooltipPopup>
    </Tooltip>
  )
}
