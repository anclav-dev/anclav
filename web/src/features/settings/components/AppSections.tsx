/* Settings → App: General and About. The look is veil's settings sections
   (`settings-layout`): one card under the page's own title, rows «title and note on the
   left — control on the right». The language is the core's setting; About is
   what this build is. */
import { useState } from 'react'
import {
  ActivityIcon, AppWindowIcon, CheckIcon, CopyIcon, DownloadIcon, ExternalLinkIcon, HashIcon, HeartPulseIcon, InfoIcon, LanguagesIcon,
  PanelTopIcon, RefreshCwIcon, RotateCwIcon, StethoscopeIcon,
} from 'lucide-react'

import { api, errorMessage, type AppSettings, type AppUpdateCheck, type AppUpdateProgress } from '~/shared/api'
import { appUpdateProgressError, useAppUpdate } from '~/shared/app-update-store'
import { clearLastEditor, rememberLastEditor, useExternalAppsCatalog } from '~/shared/external-apps-store'
import { LANGS, lang, setLang, t, type Lang } from '~/shared/i18n'
import type { SpotlightTarget } from '~/shared/lib/spotlight'
import { useUsage } from '~/shared/lib/use-usage'
import { bytesWord, usageWords } from '~/shared/profile-words'
import { Button, InlineButton } from '~/shared/ui/button'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Skeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { Switch } from '~/shared/ui/switch'
import { showError } from '~/shared/ui/error-toast'
import type { SettingsSectionId } from '../model'
import { isSafeAppReleaseUrl } from './app-update'
import { SystemHealthDialog } from './SystemHealthDialog'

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
      <DefaultEditorRow />
      <MenuBarRow value={value?.menuBarIcon ?? null} error={error} onRetry={onRetry} onChange={onChange} />
    </SettingsSection>
  )
}

/** Default IDE or AI manager opened by the primary button in a running profile. */
function DefaultEditorRow() {
  const { apps, lastEditorId } = useExternalAppsCatalog()
  const installed = apps.filter(a => a.installed)
  const editors = installed.filter(a => a.directRemote)
  const managers = installed.filter(a => !a.directRemote)
  const options: SelectOption<string>[] = [
    { value: '', label: t('Automatic') },
    ...editors.map(a => ({ value: a.id, label: a.title, group: t('Editors') })),
    ...managers.map(a => ({ value: a.id, label: a.title, group: t('AI managers') })),
  ]
  const current = lastEditorId && installed.some(a => a.id === lastEditorId) ? lastEditorId : ''
  return (
    <SettingsRow title={t('Default editor')} icon={<AppWindowIcon />}
      description={t('Opened by the main action button in a running profile.')}
      control={(
        <OptionSelect<string>
          label={t('Default editor')}
          className="w-48"
          value={current}
          options={options}
          onChange={next => {
            if (next) rememberLastEditor(next)
            else clearLastEditor()
          }}
        />
      )} />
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
  return (
    <SettingsRow title={t('Show the icon in the menu bar')} icon={<PanelTopIcon />}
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
          : <Switch aria-label={t('Show the icon in the menu bar')} checked={shown} onCheckedChange={v => toggle(Boolean(v))} />} />
  )
}

export function AboutSettings({
  value,
  checkAppUpdate,
  openReleaseUrl,
  onNavigateSection,
  onSettingsChange,
}: {
  value: AppSettings['about']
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
      <AutoUpdateRow />
      <SettingsRow title={t('Build')} icon={<HashIcon />} control={<Mono>{value.build}</Mono>} />
      <UseRow />
      <DiagnosticsRow onNavigateSection={onNavigateSection} onSettingsChange={onSettingsChange} />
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
            className="h-full bg-foreground transition-[width] duration-150 ease-out motion-reduce:transition-none"
            style={{ width: `${pct}%` }}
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
    return (
      <span className="inline-flex flex-wrap items-center gap-2">
        <span>{t('Update ready (v{version})', { version: progress.version })}</span>
        <span className="text-muted-foreground">· {t('Running machines stay running.')}</span>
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

  return (
    <SettingsRow
      title={t('Version')}
      icon={<InfoIcon />}
      status={versionUpdateStatus({ progress, result, failure, openRelease, onCancel: () => { void store.cancel() } })}
      control={(
        <div className="flex flex-wrap items-center gap-2">
          <Mono>{version}</Mono>
          {progress.state === 'ready' ? (
            <Button size="xs" disabled={store.installing} onClick={() => { void store.install() }}>
              {store.installing ? <Spinner size="xs" /> : <RotateCwIcon aria-hidden />}
              {t('Restart to update')}
            </Button>
          ) : canDownload ? (
            <Button size="xs" disabled={busy} onClick={() => { void store.download() }}>
              <DownloadIcon aria-hidden />
              {t('Download update')}
            </Button>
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
      description={t('Check for updates on startup and download signed updates in the background.')}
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
        ? t('The app {app} · machines {machines}', { app: bytesWord(usage.app.memory), machines: bytesWord(machines) })
        : undefined}
      control={usage
        ? <span className="text-sm text-muted-foreground tabular-nums">{usageWords(usage.total)}</span>
        : <Skeleton className="h-4 w-32" />} />
  )
}

export function Mono({ children }: { children: string }) {
  return <span className="font-mono text-xs text-muted-foreground">{children}</span>
}
