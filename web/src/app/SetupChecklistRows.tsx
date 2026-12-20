/* The actionable setup checklist rows shown on the first-run setup screen
   (`app/NoImageScreen.tsx`): guest image (with live download / verify / install
   progress or collapsible local build instructions) and optional SSH host
   entries. */
import { HardDriveDownloadIcon, TerminalIcon } from 'lucide-react'
import type { ReactNode } from 'react'

import { BUILD_COMMAND, DIRECT_LINE, downloadLine, type ImageDownloadState } from '~/features/image'
import { errorMessage, type ImageDownload, type LocalImage } from '~/shared/api'
import { t } from '~/shared/i18n'
import { desktopPlatform } from '~/shared/lib/platform'

import { CommandBlock } from '~/shared/ui/code'
import { Dot } from '~/shared/ui/dot'
import { Fold } from '~/shared/ui/fold'
import { Progress } from '~/shared/ui/progress'
import { Spinner } from '~/shared/ui/spinner'
import { Switch } from '~/shared/ui/switch'
import { sizeText } from '~/shared/format'

function SetupRow({ icon, title, aside, children }: {
  icon: ReactNode
  title: ReactNode
  aside?: ReactNode
  children: ReactNode
}) {
  return (
    <div className="flex items-start gap-3 px-5 py-4">
      <span aria-hidden className="mt-0.5 shrink-0 text-muted-foreground [&>svg]:size-4">
        {icon}
      </span>
      <div className="min-w-0 flex-1">
        <div className="flex flex-wrap items-center justify-between gap-x-3 gap-y-1">
          <div className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-0.5 text-sm font-medium text-foreground">
            {title}
          </div>
          {aside ? <div className="shrink-0">{aside}</div> : null}
        </div>
        {children}
      </div>
    </div>
  )
}

export function GuestImageRow({ state, ready, ended, importError, localImage = null }: {
  state: ImageDownloadState
  ready: boolean
  ended: string | null
  importError: string | null
  localImage?: LocalImage | null
}) {
  return (
    <SetupRow
      icon={<HardDriveDownloadIcon />}
      title={t('VM runtime')}
      aside={<ImageStatus state={state} ready={ready} localImage={localImage} />}
    >
      <ImageBody state={state} ready={ready} ended={ended} localImage={localImage} />
      {!ready && importError ? (
        <p role="alert" className="mt-1.5 select-text text-xs text-destructive-foreground">
          {importError}
        </p>
      ) : null}
    </SetupRow>
  )
}

export function SshHostsRow({ enabled, disabled, error, onToggle }: {
  enabled: boolean
  disabled: boolean
  error: string | null
  onToggle: (on: boolean) => void
}) {
  return (
    <SetupRow
      icon={<TerminalIcon />}
      title={t('SSH hosts')}
      aside={(
        <Switch
          aria-label={t('Add Host entries')}
          checked={enabled}
          disabled={disabled}
          onCheckedChange={v => onToggle(Boolean(v))}
        />
      )}
    >
      <p className="mt-1 text-xs text-muted-foreground">
        {t('Lets external editors and terminal tools connect directly by profile name. Optional — change anytime in Settings.')}
      </p>
      {error ? (
        <p role="alert" className="mt-1.5 select-text text-xs text-destructive-foreground">
          {error}
        </p>
      ) : null}
    </SetupRow>
  )
}

function ImageStatus({ state, ready, localImage }: { state: ImageDownloadState; ready: boolean; localImage: LocalImage | null }) {
  if (ready) {
    return (
      <span className="inline-flex items-center gap-1.5 text-xs text-foreground">
        <Dot tone="ok" />
        {t('Ready')}
      </span>
    )
  }
  if (state.download?.state === 'running') {
    const pct = progressFraction(state.download)
    return (
      <span className="inline-flex items-center gap-1.5 text-xs text-muted-foreground tabular-nums">
        <Spinner size="xs" aria-hidden />
        {runningStatusLabel(state.download, pct)}
      </span>
    )
  }
  if (state.offer?.state === 'available' && state.offer.bytes !== null) {
    return (
      <span className="inline-flex items-center gap-1.5 text-xs text-muted-foreground tabular-nums">
        <Dot tone="off" />
        {sizeText(state.offer.bytes)}
      </span>
    )
  }
  if (localImage) {
    return (
      <span className="inline-flex items-center gap-1.5 text-xs text-foreground">
        <Dot tone="ok" />
        {t('Local VM runtime ready')}
      </span>
    )
  }
  if (state.asking) {
    return (
      <span className="inline-flex items-center gap-1.5 text-xs text-muted-foreground">
        <Spinner size="xs" aria-hidden />
        {t('Checking…')}
      </span>
    )
  }
  if (state.failure) {
    return (
      <span className="inline-flex items-center gap-1.5 text-xs text-destructive-foreground">
        <Dot tone="broken" />
        {t('Unavailable')}
      </span>
    )
  }
  return (
    <span className="inline-flex items-center gap-1.5 text-xs text-muted-foreground">
      <Dot tone="attention" />
      {t('Manual import')}
    </span>
  )
}

function ImageBody({ state, ready, ended, localImage }: { state: ImageDownloadState; ready: boolean; ended: string | null; localImage: LocalImage | null }) {
  if (ready) {
    return (
      <p role="status" className="mt-1 text-xs text-muted-foreground">
        {t('VM runtime installed and verified. You are ready to start.')}
      </p>
    )
  }
  if (state.download?.state === 'running') {
    return (
      <div className="mt-1.5 flex flex-col gap-1.5">
        <p role="status" className="text-xs text-foreground tabular-nums">{downloadLine(state.download)}</p>
        <Progress value={progressFraction(state.download)} label={t('VM runtime download')} />
        <p className="text-2xs text-muted-foreground">{DIRECT_LINE()}</p>
      </div>
    )
  }
  if (state.offer?.state === 'available' && state.offer.bytes !== null) {
    return (
      <div className="mt-1 flex flex-col gap-1">
        <p role="status" className={ended ? 'select-text text-xs text-foreground' : 'text-xs text-muted-foreground'}>
          {ended ?? t('Checked automatically before installation. {direct}', { direct: DIRECT_LINE() })}
        </p>
        {ended ? <p className="text-2xs text-muted-foreground">{DIRECT_LINE()}</p> : null}
      </div>
    )
  }
  if (localImage) {
    return (
      <p role="status" className="mt-1 text-xs text-muted-foreground">
        {t('A ready VM runtime is already on this computer ({path}). Install it in one click without downloading.', { path: localImage.displayPath })}
      </p>
    )
  }
  if (state.asking) {
    return <p role="status" className="mt-1 text-xs text-muted-foreground">{t('Looking for the VM runtime…')}</p>
  }
  if (state.failure) {
    return (
      <div className="mt-1 flex flex-col gap-1">
        <p role="status" className="select-text text-xs text-foreground">{errorMessage(state.failure)}</p>
        <p className="text-2xs text-muted-foreground">{t('Retry checking for a release, or import a built image folder.')}</p>
      </div>
    )
  }
  const isWin = desktopPlatform() === 'windows'
  const notYet = state.offer?.state === 'otherVersion'
    ? (isWin
        ? t('The published VM runtime is for another version of anclav: update the app.')
        : t('The published VM runtime is for another version of anclav. Update the app, import a folder, or build it locally.'))
    : (isWin
        ? t('No VM runtime is published yet. Import an existing runtime folder.')
        : t('No VM runtime is published yet. Import an existing runtime folder or build it locally.'))
  return (
    <div className="mt-1.5 flex flex-col gap-2">
      <p role="status" className="text-xs text-muted-foreground">{notYet}</p>
      {isWin ? null : (
        <Fold title={t('Build locally')}>
          <CommandBlock command={BUILD_COMMAND} />
        </Fold>
      )}
    </div>
  )
}

/** 0–1 during a download with a known size; `null` when unknown or verifying/installing. */
function progressFraction(download: Extract<ImageDownload, { state: 'running' }>): number | null {
  return download.step === 'download' && download.total > 0
    ? Math.min(1, Math.max(0, download.done / download.total))
    : null
}

function runningStatusLabel(download: Extract<ImageDownload, { state: 'running' }>, pct: number | null): string {
  if (pct !== null) return `${Math.round(pct * 100)}%`
  switch (download.step) {
    case 'download': return t('Downloading…')
    case 'check': return t('Verifying…')
    case 'import': return t('Installing…')
  }
}
