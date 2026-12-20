/* The first-run setup screen when no guest image is installed yet (ADR 0027):
   a calm two-step checklist in Geist Dark for the guest image download/import
   and optional SSH host entries — with a bottom guarantee strip covering
   macOS Keychain encryption, zero admin prompts, and untouched network
   settings. «Later» leaves the app usable right away. */
import { KeyRoundIcon, ServerIcon, ShieldCheckIcon } from 'lucide-react'
import { useCallback, useEffect, useRef, useState } from 'react'

import { useImageDownload, type ImageDownloadState } from '~/features/image'
import { api, CoreError, errorMessage, type ImageDownload, type LocalImage } from '~/shared/api'
import { desktopPlatform } from '~/shared/lib/platform'
import { t } from '~/shared/i18n'
import { useProfiles } from '~/shared/profiles-store'
import { Button } from '~/shared/ui/button'
import { Panel } from '~/shared/ui/panel'
import { Spinner } from '~/shared/ui/spinner'
import { Wordmark } from '~/shared/ui/wordmark'

import { GuestImageRow, SshHostsRow } from './SetupChecklistRows'
import { Hint } from '~/shared/ui/hint'

function useSshSetup(initialConfig?: boolean) {
  const [enabled, setEnabled] = useState(initialConfig ?? false)
  const [loading, setLoading] = useState(initialConfig === undefined)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const busyRef = useRef(false)
  const touchedRef = useRef(false)

  useEffect(() => {
    if (initialConfig !== undefined) return
    let cancelled = false
    api.appSettings().then(s => {
      if (cancelled) return
      if (!touchedRef.current) setEnabled(s.ssh.writeConfig)
    }, () => {}).finally(() => {
      if (!cancelled) setLoading(false)
    })
    return () => { cancelled = true }
  }, [initialConfig])

  const toggle = (on: boolean) => {
    if (busyRef.current) return
    busyRef.current = true
    touchedRef.current = true
    setBusy(true)
    setError(null)
    api.setSshConfig(on)
      .then(next => setEnabled(next.ssh.writeConfig), (err: unknown) => setError(errorMessage(err)))
      .finally(() => {
        busyRef.current = false
        setBusy(false)
      })
  }

  return { enabled, disabled: busy || loading, error, toggle }
}

export function NoImageScreen({ onDone, onLater, onConnectServer, initialSshConfig, hasProfiles, onCreateFirstProfile }: {
  onDone: () => void
  onLater: () => void
  /** Dismisses setup and jumps straight to Settings → Servers (Thin Client mode). */
  onConnectServer?: () => void
  /** Initial SSH config state when already loaded by `ImageGate`. */
  initialSshConfig?: boolean
  /** Overrides whether any profiles already exist (defaults to the profiles store). */
  hasProfiles?: boolean
  /** Opens NewProfileDialog directly when setup completes with zero profiles. */
  onCreateFirstProfile?: () => void
}) {
  const { state: profilesState } = useProfiles()
  const [ready, setReady] = useState(false)
  const markReady = useCallback(() => setReady(true), [])
  const d = useImageDownload(true, markReady)
  const [localImage, setLocalImage] = useState<LocalImage | null>(null)
  const [importing, setImporting] = useState(false)
  const [importError, setImportError] = useState<string | null>(null)
  const ssh = useSshSetup(initialSshConfig)

  useEffect(() => {
    let cancelled = false
    api.findLocalImage().then(found => { if (!cancelled) setLocalImage(found) }, () => {})
    return () => { cancelled = true }
  }, [])

  const installLocal = () => {
    if (!localImage || importing) return
    setImporting(true)
    setImportError(null)
    api.importImageFrom(localImage.path)
      .then(() => setReady(true), (err: unknown) => setImportError(errorMessage(err)))
      .finally(() => setImporting(false))
  }

  const importImage = () => {
    setImporting(true)
    setImportError(null)
    api.importImage()
      .then(next => { if (next) setReady(true) }, (err: unknown) => setImportError(errorMessage(err)))
      .finally(() => setImporting(false))
  }

  const startDownload = () => {
    setImportError(null)
    d.start()
  }

  const retryOffer = () => {
    setImportError(null)
    d.ask()
  }

  const isReady = ready || d.offer?.state === 'upToDate' || d.download?.state === 'done' || d.download?.state === 'upToDate'
  const ended = endedLine(d.download)
  const noProfiles = hasProfiles !== undefined
    ? !hasProfiles
    : (profilesState.status === 'ready' && profilesState.profiles.length === 0)
  const finishFirstProfile = () => {
    if (onCreateFirstProfile) onCreateFirstProfile()
    else onDone()
  }

  return (
    <div
      data-start-screen
      data-image-gate
      className="fixed inset-0 z-gate flex flex-col items-center overflow-y-auto bg-chrome px-6 pt-12 pb-8"
    >
      {/* The window is dragged by its top, as everywhere. */}
      <div data-tauri-drag-region aria-hidden className="fixed inset-x-0 top-0 h-(--workspace-topbar-height)" />

      <div className="my-auto w-full max-w-dialog-md animate-enter motion-reduce:animate-none">
        <header>
          <Wordmark />
          <h1 className="mt-4 text-2xl font-medium tracking-tight text-foreground">
            {t('Set up anclav')}
          </h1>
          <p className="mt-1.5 text-sm text-muted-foreground">
            {t('Set up once on this computer before starting your first private machine.')}
          </p>
        </header>

        <Panel flush className="mt-6">
          <div className="stage-panel-divided">
            <GuestImageRow state={d} ready={isReady} ended={ended} importError={importError} localImage={localImage} />
            <SshHostsRow
              enabled={ssh.enabled}
              disabled={ssh.disabled}
              error={ssh.error}
              onToggle={ssh.toggle}
            />
          </div>
        </Panel>

        <SetupActions
          state={d}
          ready={isReady}
          noProfiles={noProfiles}
          ended={ended}
          localImage={localImage}
          importing={importing}
          onStart={startDownload}
          onRetry={retryOffer}
          onInstallLocal={installLocal}
          onImport={importImage}
          onDone={noProfiles ? finishFirstProfile : onDone}
          onConnectServer={onConnectServer}
          onLater={onLater}
        />

        <SetupGuaranteeFooter />
      </div>
    </div>
  )
}

function SetupGuaranteeFooter() {
  return (
    <footer className="mt-6 flex flex-col gap-2 border-t border-border/60 pt-4 text-xs text-muted-foreground">
      <div className="flex items-start gap-2">
        <KeyRoundIcon aria-hidden className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
        <span>
          {desktopPlatform() === 'windows'
            ? t('Your Secret Store is encrypted locally with one master key protected by Windows DPAPI — switch to 1Password or Bitwarden anytime in Settings.')
            : desktopPlatform() === 'linux'
              ? t('Your Secret Store is encrypted locally with one master key in Secret Service — switch to 1Password or Bitwarden anytime in Settings.')
              : t('Your Secret Store is encrypted locally with one master key in macOS Keychain — switch to 1Password or Bitwarden anytime in Settings.')}
        </span>
      </div>
      <div className="flex items-start gap-2">
        <ShieldCheckIcon aria-hidden className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
        <span>{t("No administrator password required · This computer's network settings are never modified.")}</span>
      </div>
    </footer>
  )
}

function SetupActions({ state, ready, noProfiles, ended, localImage, importing, onStart, onRetry, onInstallLocal, onImport, onDone, onConnectServer, onLater }: {
  state: ImageDownloadState
  ready: boolean
  noProfiles: boolean
  ended: string | null
  localImage: LocalImage | null
  importing: boolean
  onStart: () => void
  onRetry: () => void
  onInstallLocal: () => void
  onImport: () => void
  onDone: () => void
  onConnectServer?: () => void
  onLater: () => void
}) {
  const running = state.download?.state === 'running' ? state.download : null
  const available = !running && !state.asking && !state.failure
    && state.offer?.state === 'available' && state.offer.bytes !== null
  const localPrimary = !ready && !running && !available && localImage !== null
  const manualOnly = !ready && !running && !state.asking && !state.failure && !available && !localPrimary

  return (
    <div className="mt-5 flex flex-wrap items-center justify-between gap-3">
      <div className="flex flex-wrap items-center gap-2">
        {ready ? (
          <Button size="lg" onClick={onDone}>
            {noProfiles ? t('Create first profile') : t('Continue')}
          </Button>
        ) : running ? (
          <>
            <Button size="lg" disabled>
              <Spinner />
              {runningButtonLabel(running)}
            </Button>
            {running.step === 'download' ? (
              <Button variant="outline" size="lg" onClick={state.cancel}>{t('Cancel')}</Button>
            ) : null}
          </>
        ) : available ? (
          <Button size="lg" disabled={importing} onClick={onStart}>
            {ended ? t('Download again') : t('Download VM runtime')}
          </Button>
        ) : localPrimary ? (
          <Hint wrap text={t('Use the system already found on this computer; nothing to download')}>
            <Button size="lg" disabled={importing} onClick={onInstallLocal}>
              {importing ? <Spinner /> : null}
              {t('Install local runtime')}
            </Button>
          </Hint>
        ) : state.asking ? (
          <Button size="lg" disabled>
            <Spinner />
            {t('Checking…')}
          </Button>
        ) : state.failure ? (
          <Button size="lg" disabled={importing} onClick={onRetry}>{t('Retry')}</Button>
        ) : (
          <Button size="lg" disabled={importing} onClick={onImport}>
            {importing ? <Spinner /> : null}
            {t('Import folder…')}
          </Button>
        )}

        {!ready && !running && available && localImage ? (
          <Button variant="outline" size="lg" disabled={importing} onClick={onInstallLocal}>
            {importing ? <Spinner /> : null}
            {t('Install local runtime')}
          </Button>
        ) : !ready && !running && !manualOnly ? (
          <Hint wrap text={t('Pick a folder with a system you built or downloaded yourself')}>
            <Button variant="outline" size="lg" disabled={importing} onClick={onImport}>
              {importing ? <Spinner /> : null}
              {localPrimary ? t('Import another folder…') : t('Import folder…')}
            </Button>
          </Hint>
        ) : null}
      </div>

      {!ready ? (
        <div className="flex flex-wrap items-center gap-2">
          {onConnectServer ? (
            <Hint text={t('Run machines on your own server instead of this computer')}>
              <Button variant="ghost-muted" size="lg" onClick={onConnectServer}>
                <ServerIcon aria-hidden />
                {t('Connect a remote server')}
              </Button>
            </Hint>
          ) : null}
          <Hint text={t('Skip it for now; you can finish setup later')}>
            <Button variant="ghost-muted" size="lg" onClick={onLater}>{t('Later')}</Button>
          </Hint>
        </div>
      ) : null}
    </div>
  )
}

function runningButtonLabel(download: Extract<ImageDownload, { state: 'running' }>): string {
  switch (download.step) {
    case 'download': return t('Downloading…')
    case 'check': return t('Verifying…')
    case 'import': return t('Installing…')
  }
}

/** How the last try ended, when it did not finish. */
function endedLine(download: ImageDownload | null): string | null {
  if (download?.state === 'failed') return new CoreError(download.error).message
  if (download?.state === 'cancelled') return t('The download was stopped; what arrived is kept for the next try.')
  return null
}
