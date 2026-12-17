/* App settings, terminal settings, usage and entry-route state for the browser
   preview (`api-preview.ts`). Never used by the app with its core. */
import type {
  AppSettings, AppUpdateProgress, CoreApi, DoctorReportView, EntryOverrideView, EntryRouteView, ExternalAppView, HostPressure, McpClientView,
  ProfileSummary, TerminalSettings, UiSettings,
} from './api-types'
import { previewOverview } from './api-preview-overview'
import { previewUsage, previewUsageHistory } from './api-preview-usage'
import { previewEntryViewOf as entryViewOf } from './api-preview-proxies'
import { CoreError } from './core-errors'
import { GIB } from './format'
import { STORAGE_KEYS, readStored, writeStoredJson } from './storage'

import { DEFAULT_UI_SIZE, normalizeUiSize } from './appearance'

/** The page's settings, kept for the tab: a language change reloads the page. */
function readUi(): UiSettings {
  try {
    const parsed = JSON.parse(readStored(STORAGE_KEYS.previewUi) ?? '') as Partial<UiSettings>
    return {
      language: parsed.language ?? null,
      keybindings: parsed.keybindings ?? {},
      uiSize: normalizeUiSize(parsed.uiSize),
    }
  } catch {
    // Nothing kept yet.
    return { language: null, keybindings: {}, uiSize: DEFAULT_UI_SIZE }
  }
}

const uiSizeListeners = new Set<(uiSize: number) => void>()
const appUpdateListeners = new Set<(p: AppUpdateProgress) => void>()
let appUpdateProgress: AppUpdateProgress = { state: 'idle' }
let previewUpdateTimer: ReturnType<typeof setInterval> | null = null

function emitPreviewAppUpdate(next: AppUpdateProgress) {
  appUpdateProgress = next
  for (const l of appUpdateListeners) l(next)
}

function hasPreviewUpdateFlag(): boolean {
  return typeof window !== 'undefined' && new URLSearchParams(window.location.search).get('preview-update') === '1'
}

const PREVIEW_SEVERE_SINCE = Date.now() - 180_000

export function previewHostPressure(profiles: ProfileSummary[]): HostPressure {
  const raw = typeof window !== 'undefined'
    ? (new URLSearchParams(window.location.search).get('hostPressure') ?? '').trim().toLowerCase()
    : ''
  if (!raw || raw === '0' || raw === 'false') {
    return { memory: 'none', cpu: 'none', disk: 'none', heaviestProfiles: [], severeSince: {} }
  }
  const tokens = new Set(raw.split(',').map(s => s.trim()).filter(Boolean))
  const all = tokens.has('all')
  const mem = all || tokens.has('1') || tokens.has('true') || tokens.has('memory')
  const cpu = all || tokens.has('cpu')
  const disk = all || tokens.has('disk')
  // `others`: the computer is loaded by other programs, not by the machines.
  const cause = tokens.has('others') ? 'other_programs' : 'machines'
  const share = { cause, machinesPercent: cause === 'machines' ? 62 : 1 } as const
  const running = profiles.filter(p => p.state === 'running' && p.location !== 'server')
  const weights = [
    { memoryBytes: Math.round(3.4 * GIB), cpuPercent: 84 },
    { memoryBytes: Math.round(2 * GIB), cpuPercent: 31 },
  ]
  const heaviestProfiles = mem || cpu
    ? running.slice(0, 2).map((p, i) => ({
      id: p.id,
      name: p.name,
      memoryBytes: weights[i]?.memoryBytes ?? Math.round(1.1 * GIB),
      cpuPercent: weights[i]?.cpuPercent ?? 12,
    }))
    : []
  return {
    memory: mem ? 'severe' : 'none',
    cpu: cpu ? 'severe' : 'none',
    disk: disk ? 'severe' : 'none',
    ...(disk ? { diskFreeBytes: 3_800_000_000 } : {}),
    ...(cpu ? { cpuShare: share } : {}),
    ...(mem ? { memoryShare: share } : {}),
    heaviestProfiles: cause === 'machines' ? heaviestProfiles : [],
    severeSince: {
      ...(mem ? { memory: PREVIEW_SEVERE_SINCE } : {}),
      ...(cpu ? { cpu: PREVIEW_SEVERE_SINCE } : {}),
      ...(disk ? { disk: PREVIEW_SEVERE_SINCE } : {}),
    },
  }
}

const DEFAULT_ENTRY: EntryRouteView = { kind: 'off', hasPassword: false }
const DEFAULT_OVERRIDE: EntryOverrideView = { mode: 'inherit', effective: DEFAULT_ENTRY }

const PREVIEW_EXTERNAL_APPS: ExternalAppView[] = [
  { id: 't3code', title: 'T3 Code', kind: 'manager', installed: true, directRemote: false },
  { id: 'orca', title: 'Orca', kind: 'manager', installed: true, directRemote: false },
  { id: 'herdr', title: 'herdr', kind: 'manager', installed: true, directRemote: false, cliAvailable: true },
  { id: 'opencode', title: 'OpenCode', kind: 'manager', installed: false, directRemote: false },
  { id: 'claude', title: 'Claude Desktop', kind: 'manager', installed: true, directRemote: false },
  { id: 'codex', title: 'Codex', kind: 'manager', installed: false, directRemote: false },
  { id: 'cmux', title: 'cmux', kind: 'manager', installed: false, directRemote: false, cliAvailable: false },
  { id: 'superset', title: 'Superset', kind: 'manager', installed: false, directRemote: false },
  { id: 'antigravity', title: 'Antigravity', kind: 'editor', installed: false, directRemote: true },
  { id: 'cursor', title: 'Cursor', kind: 'editor', installed: true, directRemote: true },
  { id: 'windsurf', title: 'Windsurf', kind: 'editor', installed: false, directRemote: true },
  { id: 'kiro', title: 'Kiro', kind: 'editor', installed: false, directRemote: true },
  { id: 'vscode', title: 'VS Code', kind: 'editor', installed: true, directRemote: true },
  { id: 'vscodium', title: 'VSCodium', kind: 'editor', installed: false, directRemote: true },
  { id: 'zed', title: 'Zed', kind: 'editor', installed: false, directRemote: true },
]

const settings: AppSettings = {
  image: {
    id: 'debian-13-20261202t094119z',
    kernel: 'Linux 6.12.48+deb13-cloud-arm64',
    built: '2026-12-02T09:41:19Z',
    sizeMib: 2048,
    outdated: false,
    browserVersion: 'v159.0-beta.43',
    hasBrowser: true,
  },
  oldImages: { count: 2, bytes: 3_200_000_000, removeOnImport: true },
  harnessCache: {
    count: 2,
    totalBytes: 184_000_000,
    entries: [
      { id: 'claude-code', title: 'Claude Code', arch: 'linux-arm64', version: '2.1.337', size: 126_000_000 },
      { id: 'codex', title: 'Codex CLI', arch: 'linux-arm64', version: '0.174.0', size: 58_000_000 },
    ],
  },
  updateHarnesses: true,
  menuBarIcon: true,
  idle: {
    stop: true,
    stopMinutes: 30,
    giveBackMemory: true,
    browserSleep: true,
    browserSleepMinutes: 10,
    tabDiscard: true,
    tabDiscardMinutes: 15,
    batteryShorterIdle: true,
    batteryStopMinutes: 10,
    lowBatteryStopPercent: 0,
  },
  ssh: { writeConfig: false, configPath: '~/.ssh/config', includeLine: 'Include "~/Library/Application Support/Anclav/ssh_config"' },
  mcpEnabled: false,
  mcpCliPath: '/Applications/anclav.app/Contents/MacOS/anclav',
  privacy: { keepDays: 7, usedMib: 3.2, fileMib: 5, stripUploadMetadata: false },
  about: { version: '0.1.0', build: 'preview' },
}

/** The terminal's settings as the core's defaults have them, changed in memory. */
let terminal: TerminalSettings = {
  fontFamily: null, fontSize: 12, lineHeight: 120, letterSpacing: 0, fontWeight: 400, boldWeight: 700,
  cursorStyle: 'block', cursorBlink: true, theme: 'anclav', scrollback: 5000, copyOnSelect: false,
  optionAsMeta: false, rightClick: 'menu', bell: 'none', confirmClose: true, openIn: 'page', greeting: true,
}
const terminalListeners = new Set<(s: TerminalSettings) => void>()

export function isSshConfigEnabled(): boolean {
  return settings.ssh.writeConfig
}

let mcpClients: McpClientView[] = [
  { id: 'claude_desktop', title: 'Claude Desktop', detected: true, installed: false, configPath: '~/Library/Application Support/Claude/claude_desktop_config.json' },
  { id: 'cursor', title: 'Cursor', detected: true, installed: true, configPath: '~/.cursor/mcp.json' },
  { id: 'opencode', title: 'OpenCode', detected: false, installed: false, configPath: '~/.config/opencode/opencode.json' },
  { id: 'claude_code', title: 'Claude Code', detected: true, installed: false, configPath: '~/.claude.json' },
]

function previewDoctorReport(): DoctorReportView {
  return {
    ok: true,
    checks: [
      { id: 'runtime', title: 'Runtime (libkrun)', status: 'ok', summary: 'libkrun ready', detail: 'libkrun ready' },
      { id: 'guest_image', title: 'Guest image', status: 'ok', summary: 'debian-13 installed', detail: 'debian-13 installed' },
      { id: 'ssh_config', title: 'SSH config integration', status: settings.ssh.writeConfig ? 'ok' : 'warn', summary: settings.ssh.writeConfig ? 'Include installed' : 'Include not enabled', detail: settings.ssh.writeConfig ? 'Include installed' : 'Include not enabled', fixAction: settings.ssh.writeConfig ? undefined : 'enable_ssh' },
      { id: 'secret_store', title: 'Secret store', status: 'ok', summary: 'macOS Keychain ready', detail: 'macOS Keychain ready' },
      { id: 'disk_space', title: 'Cache & disk space', status: 'ok', summary: '42 GB free', detail: '42 GB free' },
    ],
  }
}

type SettingsPreviewKeys =
  | 'sshCommand' | 'openInTerminal' | 'openTerminal' | 'terminalType' | 'terminalGreeting'
  | 'terminalWindowShow' | 'terminalWindowClose' | 'terminalProfile' | 'terminalSettings'
  | 'setTerminalSettings' | 'terminalFonts' | 'onTerminalSettings' | 'onTerminalMoved'
  | 'onTerminalEnded' | 'onClosePane' | 'onMenuAction' | 'onSwipePhase'
  | 'appSettings' | 'usage' | 'usageHistory' | 'setShownProfile' | 'diskUse' | 'overview' | 'uiSettings' | 'setLanguage' | 'setKeybindings'
  | 'setUiSize' | 'onUiSize' | 'onLanguage'
  | 'setLogDays' | 'clearLogs' | 'setStripUploadMetadata' | 'setSshConfig' | 'setMcpEnabled'
  | 'listMcpClients' | 'installMcpClient' | 'uninstallMcpClient' | 'runDoctor'
  | 'importImage'
  | 'importImageFrom' | 'removeOldImages' | 'setIdle' | 'setUpdateHarnesses' | 'setMenuBarIcon'
  | 'setRemoveOldImages' | 'harnessCacheStatus' | 'clearHarnessCache' | 'copyDiagnostics'
  | 'checkAppUpdate' | 'appUpdateStatus' | 'downloadAppUpdate' | 'cancelAppUpdate'
  | 'installAppUpdate' | 'onAppUpdate' | 'openAppReleaseUrl' | 'openGithubRepo' | 'listExternalApps' | 'connectExternalApp'
  | 'getDefaultEntry' | 'setDefaultEntry' | 'chooseDefaultEntryWireguard' | 'setDefaultEntryWireguardText'
  | 'getProfileEntry' | 'setProfileEntry' | 'chooseProfileEntryWireguard' | 'setProfileEntryWireguardText'
  | 'clipboardWrite'

function previewEntryApi(later: <T>(value: T) => Promise<T>) {
  return {
    getDefaultEntry: () => later(DEFAULT_ENTRY),
    setDefaultEntry: (entry: Parameters<CoreApi['setDefaultEntry']>[0]) => later(entryViewOf(entry)),
    chooseDefaultEntryWireguard: () => later(null),
    setDefaultEntryWireguardText: () => later({ kind: 'wireguard' as const, endpoint: '198.51.100.10:51820', address: '10.66.66.2/32', hasPassword: false }),
    getProfileEntry: () => later(DEFAULT_OVERRIDE),
    setProfileEntry: (_id: string, entry: Parameters<CoreApi['setProfileEntry']>[1]) => {
      const custom: EntryRouteView | undefined = entry.custom ? entryViewOf(entry.custom) : undefined
      return later({ mode: entry.mode, custom, effective: custom ?? DEFAULT_ENTRY })
    },
    chooseProfileEntryWireguard: () => later(null),
    setProfileEntryWireguardText: () => {
      const custom: EntryRouteView = { kind: 'wireguard', endpoint: '198.51.100.10:51820', address: '10.66.66.2/32', hasPassword: false }
      return later({ mode: 'custom' as const, custom, effective: custom })
    },
  }
}

function previewAppUpdateApi(later: <T>(value: T) => Promise<T>) {
  return {
    checkAppUpdate: () => {
      if (hasPreviewUpdateFlag()) {
        return later({
          currentVersion: settings.about.version,
          latestVersion: '0.1.1',
          updateAvailable: true,
          releaseUrl: 'https://github.com/anclav-dev/anclav/releases/tag/v0.1.1',
          publishedAt: '2026-12-15T10:00:00Z',
          canInstall: true,
          downloadBytes: 39_400_000,
          notes: 'Signed 1-click in-app updates, faster browser scrolling, and lower idle memory usage.',
        })
      }
      return later({
        currentVersion: settings.about.version,
        latestVersion: settings.about.version,
        updateAvailable: false,
        releaseUrl: `https://github.com/anclav-dev/anclav/releases/tag/v${settings.about.version}`,
        canInstall: false,
      })
    },
    appUpdateStatus: () => later(appUpdateProgress),
    downloadAppUpdate: () => {
      if (previewUpdateTimer !== null) clearInterval(previewUpdateTimer)
      const total = 39_400_000
      let step = 0
      emitPreviewAppUpdate({ state: 'downloading', version: '0.1.1', done: 0, total })
      previewUpdateTimer = setInterval(() => {
        step += 1
        if (step <= 4) {
          emitPreviewAppUpdate({ state: 'downloading', version: '0.1.1', done: Math.round((total * step) / 4), total })
        } else if (step === 5) {
          emitPreviewAppUpdate({ state: 'verifying', version: '0.1.1' })
        } else {
          if (previewUpdateTimer !== null) clearInterval(previewUpdateTimer)
          previewUpdateTimer = null
          emitPreviewAppUpdate({ state: 'ready', version: '0.1.1' })
        }
      }, 260)
      return later(undefined)
    },
    cancelAppUpdate: () => {
      if (previewUpdateTimer !== null) clearInterval(previewUpdateTimer)
      previewUpdateTimer = null
      emitPreviewAppUpdate({ state: 'cancelled' })
      return later(undefined)
    },
    installAppUpdate: () => {
      emitPreviewAppUpdate({ state: 'idle' })
      return later(undefined)
    },
    onAppUpdate(listener: (p: AppUpdateProgress) => void) {
      appUpdateListeners.add(listener)
      return () => { appUpdateListeners.delete(listener) }
    },
  }
}

export function previewSettingsApi(
  later: <T>(value: T) => Promise<T>,
  listed: () => ProfileSummary[],
  stateOf: (id: string) => ProfileSummary['state'],
): Pick<CoreApi, SettingsPreviewKeys> {
  const nothing = () => later(undefined)
  const runningIds = () => listed().filter(p => p.state === 'running').map(p => p.id)
  return {
    sshCommand: id => later(`TERM=xterm-256color ssh -F /dev/null … ${id}`),
    openInTerminal: nothing,
    listExternalApps: () => later(PREVIEW_EXTERNAL_APPS),
    connectExternalApp: (profileId, appId, guestPath) => {
      settings.ssh.writeConfig = true
      const directRemote = PREVIEW_EXTERNAL_APPS.some(a => a.id === appId && a.directRemote)
      return later({
        sshAlias: `anclav-${profileId}`,
        guestPath: guestPath || '/home/dev',
        sshEnabled: true,
        launched: true,
        directRemote,
      })
    },
    openTerminal: () => Promise.reject(new CoreError({ kind: 'notRunning', code: 'notRunning' })),
    terminalType: nothing,
    terminalGreeting: nothing,
    terminalWindowShow: nothing,
    terminalWindowClose: nothing,
    terminalProfile: () => later({ id: 'work', name: 'Work' }),
    terminalSettings: () => later(terminal),
    setTerminalSettings(next) {
      terminal = next
      for (const l of terminalListeners) l(next)
      return later(next)
    },
    terminalFonts: () => later(['Andale Mono', 'Courier New', 'Menlo', 'Monaco', 'PT Mono']),
    onTerminalSettings(listener) {
      terminalListeners.add(listener)
      return () => { terminalListeners.delete(listener) }
    },
    onTerminalMoved: () => () => {},
    onTerminalEnded: () => () => {},
    onClosePane: () => () => {},
    onMenuAction: () => () => {},
    onSwipePhase: () => () => {},
    appSettings: () => later(settings),
    usageHistory: id => later(previewUsageHistory(id, runningIds(), Date.now())),
    setShownProfile: () => later(undefined),
    usage: () => later(previewUsage(runningIds(), Date.now())),
    diskUse: () => later(1_240_000_000),
    overview: from => later(previewOverview(from, id => stateOf(id) === 'running')),
    uiSettings: () => later(readUi()),
    setLanguage: language => later(void writeStoredJson(STORAGE_KEYS.previewUi, { ...readUi(), language })),
    setKeybindings: keybindings => later(void writeStoredJson(STORAGE_KEYS.previewUi, { ...readUi(), keybindings })),
    setUiSize(uiSize) {
      const next = normalizeUiSize(uiSize)
      writeStoredJson(STORAGE_KEYS.previewUi, { ...readUi(), uiSize: next })
      for (const l of uiSizeListeners) l(next)
      return later(next)
    },
    onUiSize(listener) {
      uiSizeListeners.add(listener)
      return () => { uiSizeListeners.delete(listener) }
    },
    // The preview has one page: nothing else to tell.
    onLanguage: () => () => {},
    setLogDays: () => later(settings),
    clearLogs: () => later(settings),
    setStripUploadMetadata(on) {
      settings.privacy.stripUploadMetadata = on
      return later({ ...settings, privacy: { ...settings.privacy, stripUploadMetadata: on } })
    },
    setSshConfig(on) {
      settings.ssh.writeConfig = on
      return later({ ...settings, ssh: { ...settings.ssh, writeConfig: on } })
    },
    setMcpEnabled(on) {
      settings.mcpEnabled = on
      return later({ ...settings, mcpEnabled: on })
    },
    listMcpClients: () => later(mcpClients.map(c => ({ ...c }))),
    installMcpClient: clientId => {
      mcpClients = mcpClients.map(c => (c.id === clientId ? { ...c, installed: true, detected: true } : c))
      settings.mcpEnabled = true
      return later(mcpClients.map(c => ({ ...c })))
    },
    uninstallMcpClient: clientId => {
      mcpClients = mcpClients.map(c => (c.id === clientId ? { ...c, installed: false } : c))
      return later(mcpClients.map(c => ({ ...c })))
    },
    runDoctor: () => later(previewDoctorReport()),
    importImage: () => later(null),
    importImageFrom: () => later(settings),
    removeOldImages: () => later({ bytes: settings.oldImages.bytes, settings: { ...settings, oldImages: { ...settings.oldImages, count: 0, bytes: 0 } } }),
    setIdle: value => later({ ...settings, idle: value }),
    setUpdateHarnesses: on => later({ ...settings, updateHarnesses: on }),
    setMenuBarIcon: on => later({ ...settings, menuBarIcon: on }),
    copyDiagnostics: () => later('=== anclav diagnostic report ===\nversion: 0.1.0 (preview)\n'),
    ...previewAppUpdateApi(later),
    openAppReleaseUrl: nothing,
    openGithubRepo: nothing,
    setRemoveOldImages: on => later({ ...settings, oldImages: { ...settings.oldImages, removeOnImport: on } }),
    harnessCacheStatus: () => later(settings.harnessCache ?? { count: 0, totalBytes: 0, entries: [] }),
    clearHarnessCache: () => {
      const prev = settings.harnessCache ?? { count: 0, totalBytes: 0, entries: [] }
      const empty = { count: 0, totalBytes: 0, entries: [] }
      settings.harnessCache = empty
      return later({ count: prev.count, bytes: prev.totalBytes, settings: { ...settings, harnessCache: empty } })
    },
    ...previewEntryApi(later),
    clipboardWrite: text => navigator.clipboard.writeText(text),
  }
}
