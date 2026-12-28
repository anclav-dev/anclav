/* App settings and host-level API types (re-exported from `api-types.ts`). */

import type { Lang } from './i18n'
import type { ImageInfo } from './api-types-image'
import type { Overview } from './api-types-overview'
import type { CoreErrorData } from './core-error-types'
import type { WslReadiness } from './win-bridge'

export type Use = { memory: number; cpu?: number; up?: number }

/** Pre-start host RAM or disk warning for a local machine. */
export type ResourceWarning =
  | {
    code: 'lowRam'
    profileMib: number
    runningVmsMib: number
    projectedVmsMib: number
    hostTotalMib: number
    hostAvailableMib?: number
  }
  | {
    code: 'lowDisk'
    freeMib: number
    thresholdMib: number
  }

/** Result of the pre-start local host resource check. */
export type StartResourceCheck = {
  ok: boolean
  warnings: ResourceWarning[]
}

/** The running machines' use by profile id, the app's, and both together. */
/** One reading of a machine's use: when (ms since 1970), its share of all of
 *  this computer's cores (percent), its memory (bytes). */
export type UsageSample = { at: number; cpu?: number; memory: number }

/** `cores`: this computer's logical cores; each `cpu` is a share of all of them. */
export type Usage = { machines: Record<string, Use>; app: Use; total: Use; cores?: number }

/** The page's own settings, kept by the core: the interface language (none:
 *  English, not picked), the shortcuts the person rebound, and the root
 *  interface font size (`14..=20` px, default `17`). */
export type UiSettings = { language: Lang | null; keybindings: Record<string, string>; uiSize: number }

/** One verified harness binary kept in the host cache. */
export type HarnessCacheEntry = {
  id: string
  title: string
  arch: string
  version: string
  size: number
}

/** Host-side SHA-256-verified harness binary cache summary (Settings → Storage). */
export type HarnessCacheView = {
  count: number
  totalBytes: number
  entries: HarnessCacheEntry[]
}

/** Result of clearing the host harness cache. */
export type ClearedHarnessCache = {
  count: number
  bytes: number
  settings: AppSettings
}

/** Result of checking GitHub Releases for a newer desktop app version. */
export type AppUpdateCheck = {
  currentVersion: string
  latestVersion: string
  updateAvailable: boolean
  releaseUrl: string
  publishedAt?: string
  /** True when a signed `.app.tar.gz` update can be installed in place. */
  canInstall?: boolean
  /** Signed `.app.tar.gz` archive size in bytes, when available. */
  downloadBytes?: number
  /** Concise release notes from the signed manifest, when available. */
  notes?: string
}

/** Live state of an in-app desktop update download / installation. */
export type AppUpdateProgress =
  | { state: 'idle' }
  | { state: 'downloading'; version: string; done: number; total: number }
  | { state: 'verifying'; version: string }
  | { state: 'ready'; version: string }
  | { state: 'failed'; version: string; error: CoreErrorData }
  | { state: 'cancelled' }

/** How anclav alerts the person when an AI agent asks to use a tool on this computer. */
export type ToolAskAlert = 'notify' | 'focus' | 'both'

/** The app's own settings (Settings). */
export type AppSettings = {
  /** None until a guest image is imported. */
  image: ImageInfo | null
  /** Active Camoufox tag (installed override if present, else image/pinned tag). */
  currentBrowserVersion?: string
  /** Images no machine and no profile needs any more; `removeOnImport`: they
   *  go after every import. */
  oldImages: { count: number; bytes: number; removeOnImport: boolean }
  /** Host-side SHA-256-verified harness binary cache. */
  harnessCache?: HarnessCacheView
  /** What a running machine nobody uses does. */
  idle: {
    stop: boolean
    stopMinutes: number
    giveBackMemory: boolean
    browserSleep: boolean
    browserSleepMinutes: number
    tabDiscard: boolean
    tabDiscardMinutes: number
    batteryShorterIdle: boolean
    batteryStopMinutes: number
    lowBatteryStopPercent: number
  }
  /** Harnesses the catalog has newer are updated after a machine starts. */
  updateHarnesses: boolean
  /** The app's icon in the menu bar. */
  menuBarIcon: boolean
  /** How anclav alerts the person when an AI agent asks to use a tool on this computer. */
  toolAskAlert: ToolAskAlert
  /** Whether the OS is configured to launch anclav on user login. */
  launchAtLogin?: boolean
  /** Automatically download newer local guest images when available. */
  autoUpdateImages?: boolean
  /** Automatically update outdated server parts on remote servers. */
  autoUpdateServerParts?: boolean
  ssh: {
    /** A `Host` entry per profile, included from the ssh config. */
    writeConfig: boolean
    /** Keep stopped local VMs off when an SSH client reconnects. */
    noAutostart?: boolean
    configPath: string
    /** The line the ssh config includes our file with. */
    includeLine: string
    /** Why the app runs from a place gone when it quits, if it does: a macOS
     * `/AppTranslocation/` copy, or a Linux AppImage others can replace. */
    temporaryPlace?: 'appTranslocated' | 'appImageShared' | 'appImageMissing' | 'cliLauncherNotWritten' | null
    /** Connections other apps kept to a path that no longer works were turned off at start. */
    integrationsOff?: boolean
    /** Apps whose connection names such a path in a config anclav does not write (it has comments). */
    integrationsByHand?: string[]
  }
  /** Host-side MCP server (`anclav mcp`) over stdio; opt-in, off by default. */
  mcpEnabled?: boolean
  /** Resolved path to the `anclav` CLI binary for host MCP client configs. */
  mcpCliPath?: string
  privacy: { keepDays: number; usedMib: number; fileMib: number; stripUploadMetadata: boolean }
  about: { version: string; build: string }
}

export type ExternalAppKind = 'manager' | 'editor'

export type ExternalAppView = {
  id: string
  title: string
  kind: ExternalAppKind
  installed: boolean
  directRemote: boolean
  cliAvailable?: boolean
  iconDataUrl?: string
}

export type ConnectExternalResult = {
  sshAlias: string
  guestPath: string
  sshEnabled: boolean
  launched: boolean
  directRemote: boolean
  cliAvailable?: boolean
}

/** One allowlisted host MCP client (Claude Desktop, Cursor, OpenCode, Claude Code). */
export type McpClientView = {
  id: string
  title: string
  detected: boolean
  installed: boolean
  configPath: string
}

export type DoctorCheckStatus = 'ok' | 'warn' | 'fail'

export type DoctorFixAction =
  | 'download_image'
  | 'enable_ssh'
  | 'open_integrations'
  | 'open_secrets'
  | 'clear_caches'

export type DoctorCheckView = {
  id: string
  title: string
  status: DoctorCheckStatus
  summary: string
  detail: string
  fixAction?: DoctorFixAction
}

export type DoctorReportView = {
  ok: boolean
  checks: DoctorCheckView[]
}

/** Context sent to the quit-confirmation dialog when the user requests to quit. */
export type QuitRequestInfo = {
  runningLocal: number
  runningRemote: number
  openBrowsers: number
}

/** Privacy-first opt-in telemetry state, endpoint, and live JSON payload preview. */
export type TelemetryView = {
  enabled: boolean
  asked: boolean
  envDisabled: boolean
  installId: string | null
  endpoint: string
  previewJson: string
}

/** Locally redacted error report preview ready for review before sending. */
export type ErrorReportPreview = {
  json: string
  endpoint: string
}

/** Host-level app settings and overview operations. */
export type AppSettingsApi = {
  appSettings(): Promise<AppSettings>
  /** What the running machines and the app use of this computer now. */
  usage(): Promise<Usage>
  /** A running machine's use over the last 15 minutes (no `id`: all running machines together), oldest first, kept by the app for charts. */
  usageHistory(id: string | null): Promise<UsageSample[]>
  /** The profile the main window shows (none: no profile), for the app menu's «Profile Settings…». */
  setShownProfile(id: string | null): Promise<void>
  /** What the profile's disk really takes on this computer, in bytes (a stopped machine's too); none before the disk was made. */
  diskUse(id: string): Promise<number | null>
  /** Every profile at a glance, its days from `from` (a local day number) on. */
  overview(from: number): Promise<Overview>
  /** Read once before the first render. */
  uiSettings(): Promise<UiSettings>
  setLanguage(language: Lang): Promise<void>
  /** Replaces the rebound shortcuts; `{}` puts every default back. */
  setKeybindings(keybindings: Record<string, string>): Promise<void>
  /** Persists the root interface font size (`14..=20` px) and broadcasts to all windows. */
  setUiSize(uiSize: number): Promise<number>
  onUiSize(listener: (uiSize: number) => void): () => void
  /** The interface language was changed (in any window). */
  onLanguage(listener: () => void): () => void
  setLogDays(days: number): Promise<AppSettings>
  /** Updates per-file connection log rotation limit in MiB (`1..=250`). */
  setLogFileMib(fileMib: number): Promise<AppSettings>
  clearLogs(): Promise<AppSettings>
  setStripUploadMetadata(on: boolean): Promise<AppSettings>
  setSshConfig(on: boolean): Promise<AppSettings>
  setSshNoAutostart(on: boolean): Promise<AppSettings>
  setMcpEnabled(on: boolean): Promise<AppSettings>
  /** Lists allowlisted host MCP clients and whether anclav is installed in each. */
  listMcpClients(): Promise<McpClientView[]>
  /** Installs anclav MCP entry into one allowlisted host client config. */
  installMcpClient(clientId: string): Promise<McpClientView[]>
  /** Removes anclav MCP entry from one allowlisted host client config. */
  uninstallMcpClient(clientId: string): Promise<McpClientView[]>
  /** Runs structured, sanitized system health checks with optional 1-click fix hints. */
  runDoctor(): Promise<DoctorReportView>
  /** Asks for an image folder; `null` when the person closed the panel. */
  importImage(): Promise<AppSettings | null>
  /** Imports a validated local image folder discovered by `findLocalImage`. */
  importImageFrom(path: string): Promise<AppSettings>
  /** Removes the old images now: what that freed, and the settings after. */
  removeOldImages(): Promise<{ bytes: number; settings: AppSettings }>
  setRemoveOldImages(on: boolean): Promise<AppSettings>
  /** Inspects the host-side SHA-256-verified harness binary cache. */
  harnessCacheStatus(): Promise<HarnessCacheView>
  /** Clears every cached harness binary on the host. */
  clearHarnessCache(): Promise<ClearedHarnessCache>
  setIdle(value: AppSettings['idle']): Promise<AppSettings>
  setUpdateHarnesses(on: boolean): Promise<AppSettings>
  setMenuBarIcon(on: boolean): Promise<AppSettings>
  /** Sets how anclav alerts the person about incoming computer-tool requests. */
  setToolAskAlert(alert: ToolAskAlert): Promise<AppSettings>
  /** Enables or disables OS autostart on login (macOS LaunchAgent / Linux XDG autostart). */
  setLaunchAtLogin(on: boolean): Promise<AppSettings>
  /** Persists auto-update preferences for local guest images and remote server parts. */
  setAutoUpdateComponents(opts: { images?: boolean; serverParts?: boolean }): Promise<AppSettings>
  /** Confirms quitting the desktop app (`stopMachines`: stop running local VMs first). */
  confirmAppQuit(stopMachines: boolean): Promise<void>
  /** Cancels a pending quit confirmation so the host clears its unacknowledged-quit timer. */
  cancelAppQuit(): Promise<void>
  /** Fires when the user presses ⌘Q, picks Quit, or closes the main window. */
  onQuitRequested(listener: (info: QuitRequestInfo) => void): () => void
  /** Generates a sanitized diagnostic report, copies it to the clipboard, and returns it. */
  copyDiagnostics(): Promise<string>
  /** Checks GitHub Releases (signed `app-update.json` when available) for a newer desktop app version. */
  checkAppUpdate(): Promise<AppUpdateCheck>
  /** Current in-app update download/install state. */
  appUpdateStatus(): Promise<AppUpdateProgress>
  /** Downloads, verifies, and stages the latest signed desktop update in the background. */
  downloadAppUpdate(): Promise<void>
  /** Cancels an active in-app desktop update download. */
  cancelAppUpdate(): Promise<void>
  /** Atomically swaps the verified staged `.app` bundle and relaunches without stopping VMs. */
  installAppUpdate(): Promise<void>
  /** Live updates for in-app desktop update progress (`app-update` event). */
  onAppUpdate(listener: (progress: AppUpdateProgress) => void): () => void
  /** Opens an allowlist-validated GitHub Release URL in the host browser. */
  openAppReleaseUrl(url: string): Promise<void>
  /** Opens the official anclav GitHub repository in the host browser. */
  openGithubRepo(): Promise<void>
  /** Lists allowlisted external editors and AI managers and whether each is installed. */
  listExternalApps(): Promise<ExternalAppView[]>
  /** Auto-enables SSH hosts if needed and connects the profile to an allowlisted external app. */
  connectExternalApp(profileId: string, appId: string, guestPath?: string | null): Promise<ConnectExternalResult>
  /** Current opt-in telemetry state, destination URL, and live JSON payload preview. */
  telemetryState(): Promise<TelemetryView>
  /** Persists opt-in telemetry preference and marks the first-run prompt answered. */
  setTelemetry(enabled: boolean, asked: boolean): Promise<TelemetryView>
  /** Rotates the anonymous install UUIDv4 and returns the refreshed live preview. */
  resetTelemetryId(): Promise<TelemetryView>
  /** Builds a locally redacted error report JSON payload for inspection before sending. */
  buildErrorReport(code: string | null, message: string, detail: string | null): Promise<ErrorReportPreview>
  /** Submits a user-approved redacted error report JSON payload. */
  sendErrorReport(json: string): Promise<void>
  clipboardText(): Promise<string>
  clipboardWrite(text: string): Promise<void>
  winEngineStatus(): Promise<WslReadiness>
  winEngineSetup(): Promise<WslReadiness>
  onWinEngineStatus(listener: (readiness: WslReadiness) => void): () => void
}
