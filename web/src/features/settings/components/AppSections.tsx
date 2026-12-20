/* Settings → App: General and About. The look is veil's settings sections
   (`settings-layout`): one card under the page's own title, rows «title and note on the
   left — control on the right». The language is the core's setting; About is
   what this build is. */
import { useState } from 'react'
import {
  ActivityIcon, CheckIcon, CopyIcon, DownloadIcon, ExternalLinkIcon, HashIcon, HeartPulseIcon, InfoIcon, LanguagesIcon,
  PanelTopIcon, PowerIcon, RefreshCwIcon, RotateCwIcon, StethoscopeIcon,
} from 'lucide-react'

import { api, errorMessage, type AppSettings, type AppUpdateCheck, type AppUpdateProgress } from '~/shared/api'
import { appUpdateProgressError, useAppUpdate } from '~/shared/app-update-store'
import { LANGS, lang, setLang, t, type Lang } from '~/shared/i18n'
import { desktopPlatform } from '~/shared/lib/platform'
import type { SpotlightTarget } from '~/shared/lib/spotlight'
import { useUsage } from '~/shared/lib/use-usage'
import { usageWords } from '~/shared/profile-words'
import { Button, InlineButton } from '~/shared/ui/button'
import { OptionSelect } from '~/shared/ui/option-select'
import { SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Skeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { Switch } from '~/shared/ui/switch'
import { showError } from '~/shared/ui/error-toast'
import type { SettingsSectionId } from '../model'
import { isSafeAppReleaseUrl } from './app-update'
import { AutoUpdateComponentRows } from './AutoUpdateComponentRows'
import { SystemHealthDialog } from './SystemHealthDialog'
import { SystemImageUpdateRow } from './SystemImageUpdateRow'
import { TelemetryRow } from './TelemetryRow'
import { ToolAskAlertRow } from './ToolAskAlertRow'
import { Hint } from '~/shared/ui/hint'
import { memoryText } from '~/shared/format'

/** `value` null while the settings come or if loading failed (`error` non-null). */
export function GeneralSettings({ value, error = null, onRetry, onChange }: {
  value: AppSettings | null
  error?: string | null
  onRetry?: () => void
  onChange: (s: AppSettings) => void
}) {
  return (
    <SettingsSection>
      <SettingsRow title={t('Language')} icon={<LanguagesIcon />}
        description={t('The language of this app. Changing it reloads the window.')}
        control={<OptionSelect<Lang> label={t('Language')} className="w-48" value={lang()} options={LANGS}
          onChange={next => {
            if (next !== lang()) api.setLanguage(next).then(() => setLang(next), (e: unknown) => showError(e))
          }} />} />
      {desktopPlatform() !== 'windows' ? <MenuBarRow value={value?.menuBarIcon ?? null} error={error} onRetry={onRetry} onChange={onChange} /> : null}
      <ToolAskAlertRow value={value?.toolAskAlert ?? null} failed={value === null && error !== null} onChange={onChange} />
      <LaunchAtLoginRow
        value={value === null ? null : Boolean(value.launchAtLogin)}
        failed={value === null && error !== null}
        onChange={onChange}
      />
    </SettingsSection>
  )
}

/** OS autostart on user login (macOS LaunchAgent / Linux XDG autostart). */
function LaunchAtLoginRow({ value, failed, onChange }: {
  value: boolean | null
  failed: boolean
  onChange: (s: AppSettings) => void
}) {
  const [on, setOn] = useState<boolean | null>(null)
  const shown = on ?? value
  const toggle = (next: boolean) => {
    setOn(next)
    api.setLaunchAtLogin(next).then(s => { setOn(null); onChange(s) }, (e: unknown) => { setOn(null); showError(e) })
  }
  return (
    <SettingsRow
      title={t('Launch anclav at login')}
      icon={<PowerIcon />}
      description={t('Starts anclav automatically when you sign in to this computer.')}
      control={failed
        ? <Switch aria-label={t('Launch anclav at login')} checked={false} disabled />
        : shown === null
          ? <Skeleton className="h-4 w-6" />
          : <Switch aria-label={t('Launch anclav at login')} checked={shown} onCheckedChange={v => toggle(Boolean(v))} />}
    />
  )
}

/** The app's icon in the menu bar, with the running machines' load. */
function MenuBarRow({ value, error, onRetry, onChange }: {
  value: boolean | null
  error: string | null
  onRetry?: () => void
  onChange: (s: AppSettings) => void
}) {
  const [on, setOn] = useState<boolean | null>(null)
  const shown = on ?? value
  const toggle = (next: boolean) => {
    setOn(next)
    api.setMenuBarIcon(next).then(s => { setOn(null); onChange(s) }, (e: unknown) => { setOn(null); showError(e) })
  }
  const failed = shown === null && error !== null
  const label = desktopPlatform() === 'linux' ? t('Show the icon in the system tray') : t('Show the icon in the menu bar')
  return (
    <SettingsRow title={label} icon={<PanelTopIcon />}
      description={t('A click on it shows the running machines with their load, and starts or stops them.')}
      status={failed ? (
        <span role="alert" className="text-xs text-destructive-foreground">
          {error ? `${t("Couldn't load the settings")}: ${error}` : t("Couldn't load the settings")}
        </span>
      ) : undefined}
      control={failed
        ? <Button size="xs" variant="outline" onClick={onRetry}>{t('Retry')}</Button>
        : shown === null
          ? <Skeleton className="h-4 w-6" />
          : <Switch aria-label={label} checked={shown} onCheckedChange={v => toggle(Boolean(v))} />} />
  )
}

export function AboutSettings({
  value,
  currentImageId,
  autoUpdateImages,
  autoUpdateServerParts,
  checkAppUpdate,
  openReleaseUrl,
  onNavigateSection,
  onSettingsChange,
}: {
  value: AppSettings['about']
  /** Installed guest image id from `AppSettings.image`, when loaded. */
  currentImageId?: string | null
  autoUpdateImages?: boolean
  autoUpdateServerParts?: boolean
  /** Override for deterministic unit tests; defaults to `api.checkAppUpdate`. */
  checkAppUpdate?: () => Promise<AppUpdateCheck>
  /** Override for deterministic unit tests; defaults to `api.openAppReleaseUrl`. */
  openReleaseUrl?: (url: string) => Promise<void>
  onNavigateSection?: (section: SettingsSectionId, target: SpotlightTarget) => void
  onSettingsChange?: (next: AppSettings) => void
}) {
  return (
    <SettingsSection title={t('About')} icon={<InfoIcon aria-hidden />}>
      <VersionRow version={value.version} checkUpdate={checkAppUpdate} openRelease={openReleaseUrl} />
      <SystemImageUpdateRow currentImageId={currentImageId} />
      <AutoUpdateRow />
      <AutoUpdateComponentRows
        autoUpdateImages={autoUpdateImages}
        autoUpdateServerParts={autoUpdateServerParts}
        onSettingsChange={onSettingsChange}
      />
      <SettingsRow title={t('Build')} icon={<HashIcon />} control={<Mono>{value.build}</Mono>} />
      <UseRow />
      <DiagnosticsRow onNavigateSection={onNavigateSection} onSettingsChange={onSettingsChange} />
      <TelemetryRow />
    </SettingsSection>
  )
}

function updatePercent(done: number, total: number): number {
  if (total <= 0) return 0
  return Math.max(0, Math.min(100, Math.round((done / total) * 100)))
}

function versionUpdateStatus({
  progress,
  result,
  failure,
  openRelease,
  onCancel,
}: {
  progress: AppUpdateProgress
  result: AppUpdateCheck | null
  failure: unknown
  openRelease?: (url: string) => Promise<void>
  onCancel: () => void
}) {
  if (progress.state === 'downloading') {
    const pct = updatePercent(progress.done, progress.total)
    return (
      <div className="flex flex-col gap-1.5 pt-1">
        <div className="flex items-center justify-between gap-2 text-xs">
          <span>{t('Downloading v{version}', { version: progress.version })} · {pct}%</span>
          <InlineButton onClick={onCancel}>{t('Cancel')}</InlineButton>
        </div>
        <div
          role="progressbar"
          aria-label={t('Downloading v{version}', { version: progress.version })}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={pct}
          className="h-1 w-full max-w-64 overflow-hidden rounded-xs bg-border"
        >
          <div
            className="h-full w-full origin-left bg-foreground transition-transform duration-popup ease-out motion-reduce:transition-none"
            style={{ transform: `scaleX(${pct / 100})` }}
          />
        </div>
      </div>
    )
  }
  if (progress.state === 'verifying') {
    return (
      <span className="inline-flex items-center gap-1.5">
        <Spinner size="xs" />
        <span>{t('Verifying update…')}</span>
      </span>
    )
  }
  if (progress.state === 'ready') {
    const restartNote = desktopPlatform() === 'windows' ? t('Local machines stop when anclav restarts.') : t('Running machines stay running.')
    return (
      <span className="inline-flex flex-wrap items-center gap-2">
        <span>{t('Update ready (v{version})', { version: progress.version })}</span>
        <span className="text-muted-foreground">· {restartNote}</span>
      </span>
    )
  }
  if (failure !== null) {
    return <span role="alert" className="text-destructive-foreground">{errorMessage(failure)}</span>
  }
  if (result === null) return undefined
  if (!result.updateAvailable) {
    return <span>{t('Up to date (v{version})', { version: result.currentVersion })}</span>
  }
  return (
    <span className="inline-flex flex-wrap items-center gap-2">
      <span>{t('Update available: v{version}', { version: result.latestVersion })}</span>
      {isSafeAppReleaseUrl(result.releaseUrl) ? (
        <InlineButton
          tone="link"
          render={<a href={result.releaseUrl} rel="noopener noreferrer" />}
          onClick={event => {
            event.preventDefault()
            const open = openRelease ?? api.openAppReleaseUrl
            open(result.releaseUrl).catch((e: unknown) => showError(e))
          }}
        >
          {t('View release on GitHub')}
          <ExternalLinkIcon className="size-3" aria-hidden />
        </InlineButton>
      ) : null}
    </span>
  )
}

/** Manual or background-synced desktop app update row in Settings → About. */
export function VersionRow({
  version,
  checkUpdate,
  openRelease,
}: {
  version: string
  checkUpdate?: () => Promise<AppUpdateCheck>
  openRelease?: (url: string) => Promise<void>
}) {
  const store = useAppUpdate()
  const [localChecking, setLocalChecking] = useState(false)
  const [localResult, setLocalResult] = useState<AppUpdateCheck | null>(null)
  const [localFailure, setLocalFailure] = useState<unknown>(null)

  const isolated = checkUpdate !== undefined
  const checking = isolated ? localChecking : store.checking
  const result = isolated ? localResult : store.check
  const progress = store.progress
  const failure = isolated
    ? (localFailure ?? appUpdateProgressError(progress))
    : (appUpdateProgressError(progress) ?? store.error)

  const check = () => {
    if (checking) return
    if (!isolated) { void store.checkNow(); return }
    setLocalChecking(true)
    setLocalFailure(null)
    checkUpdate()
      .then(res => { setLocalResult(res) }, err => { setLocalResult(null); setLocalFailure(err) })
      .finally(() => setLocalChecking(false))
  }

  const busy = checking || progress.state === 'downloading' || progress.state === 'verifying'
  const canDownload = Boolean(result?.updateAvailable && result.canInstall && progress.state !== 'ready')
  const restartNote = desktopPlatform() === 'windows' ? t('Local machines stop when anclav restarts.') : t('Running machines stay running.')

  return (
    <SettingsRow
      title={t('Version')}
      icon={<InfoIcon />}
      status={versionUpdateStatus({ progress, result, failure, openRelease, onCancel: () => { void store.cancel() } })}
      control={(
        <div className="flex flex-wrap items-center gap-2">
          <Hint wrap text={t('The anclav version installed now')}><Mono>{version}</Mono></Hint>
          {progress.state === 'ready' ? (
            <Hint wrap text={restartNote}>
              <Button size="xs" disabled={store.installing} onClick={() => { void store.install() }}>
                {store.installing ? <Spinner size="xs" /> : <RotateCwIcon aria-hidden />}
                {t('Restart to update')}
              </Button>
            </Hint>
          ) : canDownload ? (
            <Hint wrap text={t('Downloads in the background; you restart when it suits you')}>
              <Button size="xs" disabled={busy} onClick={() => { void store.download() }}>
                <DownloadIcon aria-hidden />
                {t('Download update')}
              </Button>
            </Hint>
          ) : (
            <Button size="xs" variant="ghost" disabled={busy} onClick={check}>
              {checking ? <Spinner /> : null}
              {t('Check for updates')}
            </Button>
          )}
        </div>
      )}
    />
  )
}

/** Automatic startup & background update check + signed download switch. */
function AutoUpdateRow() {
  const { autoUpdate, setAutoUpdate } = useAppUpdate()
  return (
    <SettingsRow
      title={t('Automatic updates')}
      icon={<RefreshCwIcon />}
      description={t('Check for app and system image updates on startup; download signed app updates in the background.')}
      control={(
        <Switch
          aria-label={t('Automatic updates')}
          checked={autoUpdate}
          onCheckedChange={v => setAutoUpdate(Boolean(v))}
        />
      )}
    />
  )
}

/** Opens structured System health checks and copies a sanitized bug-report bundle. */
function DiagnosticsRow({ onNavigateSection, onSettingsChange }: {
  onNavigateSection?: (section: SettingsSectionId, target: SpotlightTarget) => void
  onSettingsChange?: (next: AppSettings) => void
}) {
  const [busy, setBusy] = useState(false)
  const [copied, setCopied] = useState(false)
  const [healthOpen, setHealthOpen] = useState(false)
  const copy = () => {
    if (busy) return
    setBusy(true)
    api.copyDiagnostics().then(
      () => {
        setCopied(true)
        window.setTimeout(() => setCopied(false), 2000)
      },
      (e: unknown) => showError(e),
    ).finally(() => setBusy(false))
  }
  return (
    <>
      <SettingsRow
        title={t('Diagnostics')}
        icon={<StethoscopeIcon />}
        description={t('Check system health or copy a sanitized system and log report for bug reports.')}
        control={(
          <div className="flex flex-wrap items-center gap-1.5">
            <Button size="xs" variant="outline" onClick={() => setHealthOpen(true)}>
              <HeartPulseIcon aria-hidden />
              {t('System health')}
            </Button>
            <Button size="xs" variant="outline" disabled={busy} onClick={copy}>
              {copied ? <CheckIcon aria-hidden /> : <CopyIcon aria-hidden />}
              {copied ? t('Copied') : t('Copy sanitized diagnostics')}
            </Button>
          </div>
        )}
      />
      <SystemHealthDialog
        open={healthOpen}
        onClose={() => setHealthOpen(false)}
        onNavigate={onNavigateSection}
        onSettingsChange={onSettingsChange}
      />
    </>
  )
}

/** What Anclav takes of this computer now: the app and its running machines. */
function UseRow() {
  const usage = useUsage()
  const machines = usage ? usage.total.memory - usage.app.memory : 0
  return (
    <SettingsRow title={t('Uses now')} icon={<ActivityIcon />}
      description={usage
        ? t('The app {app} · machines {machines}', { app: memoryText(usage.app.memory), machines: memoryText(machines) })
        : undefined}
      control={usage
        ? <span className="text-sm text-muted-foreground tabular-nums">{usageWords(usage.total)}</span>
        : <Skeleton className="h-4 w-32" />} />
  )
}

export function Mono({ children }: { children: string }) {
  return <span className="font-mono text-xs text-muted-foreground">{children}</span>
}
