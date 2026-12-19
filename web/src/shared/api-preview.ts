/* Sample data for browser preview (`npm run dev` / `VITE_PREVIEW=1`). Never used with the core. */
import type {
  ConnectionRow, CoreApi, CpuModelOption, ExitKind, ExitPin, ExitView,
  ProfileDetail, ProfileSummary, ReachOutcome, Sizes,
} from './api-types'
import { previewBrowserApi, previewBrowserSummary } from './api-preview-browser'
import { previewBundleApi } from './api-preview-bundle'
import { previewComputerToolsApi } from './api-preview-computer-tools'
import { previewFilesApi } from './api-preview-files'
import { previewFolderExists, previewFoldersApi } from './api-preview-folders'
import { previewProcessesApi } from './api-preview-processes'
import { previewPortsApi, previewPortsOf } from './api-preview-ports'
import { previewHarnessesApi } from './api-preview-harnesses'
import { isHostBuildEnabled, previewHostBuildApi, previewHostBuildMode } from './api-preview-host-build'
import { previewIdleApi, previewIdleOf, previewIdleOnState, previewKeepAwake, previewStopOf } from './api-preview-idle'
import { previewEventsApi } from './api-preview-events'
import { previewImageApi } from './api-preview-image'
import { previewIpQualityApi } from './api-preview-ip-quality'
import { previewMetaApi, previewNotesOf } from './api-preview-meta'
import { previewJournalApi } from './api-preview-journal'
import { previewProxiesApi } from './api-preview-proxies'
import {
  onPreviewConnectStep, previewExitViewOf, previewServerInfoFor, previewServersApi, previewSshExitApi,
  schedulePreviewConnect,
} from './api-preview-servers'
import { previewSnapshotsApi } from './api-preview-snapshots'
import { isSshConfigEnabled, previewHostPressure, previewSettingsApi } from './api-preview-settings'
import { previewTemplatesApi } from './api-preview-templates'
import { previewTransferApi } from './api-preview-transfer'
import { previewSecretsApi } from './api-preview-secrets'
import { previewVaultApi } from './api-preview-vault'
import { CoreError } from './core-errors'
import { changePresets, privacyOf } from './api-preview-privacy'
import { machineChanged, previewProjectsApi, projectCount } from './api-preview-projects'

/** How long the preview pretends to wait for the core. */
const DELAY_MS = 600
/** How long a sample machine takes to start or stop. */
const BOOT_MS = 1500

function later<T>(value: T, ms = DELAY_MS): Promise<T> {
  return new Promise(resolve => setTimeout(() => resolve(value), ms))
}

let profiles: ProfileSummary[] = [
  { id: 'client-a', name: 'Client A', state: 'running', exit: 'socks5', hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 }, projects: 0, browserCap: 'ready', folder: 'a1b2c3d4e501', location: 'local', diskMib: 64 * 1024, personaEnabled: true, agentsEnabled: true , encrypted: false },
  { id: 'hetzner-direct', name: 'Hetzner VPS', state: 'running', exit: 'system', hardware: { cpu: 'x86_64', cores: 4, memoryMib: 8192 }, projects: 0, browserCap: 'ready', location: 'server', serverName: 'hetzner-vps', runtimeMode: 'direct_host', diskMib: 80 * 1024, personaEnabled: false, agentsEnabled: true, vaultEnabled: true , encrypted: false },
  { id: 'personal', name: 'Personal', state: 'stopped', exit: 'wireguard', hardware: { cpu: 'Cortex-A76', cores: 4, memoryMib: 8192 }, projects: 0, browserCap: 'notInstalled', folder: 'a1b2c3d4e502', location: 'local', diskMib: 48 * 1024, personaEnabled: true, agentsEnabled: true , encrypted: false },
  { id: 'scratch', name: 'Scratch', state: 'stopped', exit: 'none', hardware: { cpu: 'Neoverse-N1', cores: 2, memoryMib: 2048 }, projects: 0, browserCap: 'notInstalled', location: 'local', diskMib: 16 * 1024, personaEnabled: false, agentsEnabled: true , encrypted: false },
]

/** The list as the core sends it: each profile with its project count and live idle state. */
function listed(): ProfileSummary[] {
  return profiles.map(p => {
    const idle = previewIdleOf(p.id, p.state, directIds.has(p.id))
    return {
      ...p, ...previewStopOf(p.id, p.state), keepAwake: previewKeepAwake(p.id), ...(idle ? { idle } : {}), projects: projectCount(p.id),
      browserCap: !withBrowser.has(p.id) ? 'notInstalled' : browserNeedsRestart.has(p.id) ? 'needsRestart' : 'ready', ...previewBrowserSummary(p.id, p.state),
      personaEnabled: withPersona.has(p.id), agentsEnabled: withAgents.has(p.id), vaultEnabled: withVault.has(p.id), encrypted: encryptedIds.has(p.id),
    }
  })
}

function stateOf(id: string): ProfileSummary['state'] {
  return profiles.find(p => p.id === id)?.state ?? 'stopped'
}

const EXITS: Record<string, ExitView> = {
  'client-a': { kind: 'socks5', endpoint: 'de-fra.proxy.example:1080', user: 'u81273', hasPassword: true, names: 'proxy', savedProxyId: 'a1b2c3d4e501', savedProxyName: 'Frankfurt Residential' },
  personal: { kind: 'wireguard', endpoint: 'nl-ams.vpn.example:51820', address: '10.64.12.7/32', hasPassword: false },
}

const EXIT_PINS: Record<string, ExitPin> = {}

const listeners = new Set<(p: ProfileSummary[]) => void>()
function notify() { for (const l of listeners) l(listed()) }
function setState(id: string, state: ProfileSummary['state']) {
  if (state === 'stopped' || state === 'starting') browserNeedsRestart.delete(id)
  previewIdleOnState(id, state, directIds.has(id))
  profiles = profiles.map(p => (p.id === id ? { ...p, state } : p))
  notify()
  machineChanged(id, state)
}

const withBrowser = new Set(['client-a', 'hetzner-direct']), withPersona = new Set(['client-a', 'personal']), withAgents = new Set(['client-a', 'hetzner-direct', 'personal', 'scratch']), withVault = new Set(['client-a', 'hetzner-direct'])
const remoteIds = new Set<string>(['hetzner-direct']), directIds = new Set<string>(['hetzner-direct']), encryptedIds = new Set<string>(), browserNeedsRestart = new Set<string>()

function detail(p: ProfileSummary): ProfileDetail {
  const cores = p.id === 'scratch' ? 2 : 4
  return {
    ...p,
    ...(remoteIds.has(p.id) ? previewServerInfoFor(p.serverName) : {}),
    exitView: EXITS[p.id] ?? { kind: 'none' as ExitKind, hasPassword: false },
    exitPin: EXIT_PINS[p.id] ?? { mode: 'off' },
    components: withBrowser.has(p.id) ? ['browser'] : [],
    sshAlias: `anclav-${p.id}`,
    sshConfigEnabled: isSshConfigEnabled(),
    location: remoteIds.has(p.id) ? 'server' : 'local',
    runtimeMode: directIds.has(p.id) ? 'direct_host' : 'micro_vm',
    encrypted: encryptedIds.has(p.id),
    hostBuildEnabled: isHostBuildEnabled(p.id),
    hostBuildMode: previewHostBuildMode(p.id),
    stale: false,
    exitChanged: false,
    outdated: false,
    resources: { cores, memoryMib: p.id === 'personal' ? 8192 : cores * 1024, diskMib: 64 * 1024 },
    device: {
      hostname: p.id === 'client-a' ? 'vm-3a91c2' : p.id === 'personal' ? 'debian-4f1c' : 'build-07',
      user: p.id === 'client-a' ? 'admin' : p.id === 'personal' ? 'sam' : 'debian',
      cpu: p.id === 'personal' ? 'cortex-a76' : 'neoverse-n1',
      timezone: p.id === 'client-a' ? 'Europe/Berlin' : 'UTC',
      locale: p.id === 'client-a' ? 'de_DE.UTF-8' : 'en_US.UTF-8',
      mac: '52:54:00:3a:91:7e',
      machineId: '6f1d2a9c3b7e4f0a8c5d1e2f3a4b5c6d',
      diskSerial: 'a3f9c2d17e5b40c8961f',
    },
    check: p.state === 'running' ? { ok: true, checks: 20, at: Date.now() / 1000 - 120, findings: [] } : undefined,
    privacy: privacyOf(p.id),
    // A disk that exists only grows.
    sizes: { ...SIZES, minDiskMib: p.id === 'scratch' ? SIZES.minDiskMib : 64 * 1024 },
    ports: remoteIds.has(p.id) && !directIds.has(p.id) ? [] : previewPortsOf(p.id),
    notes: previewNotesOf(p.id),
  }
}

function connections(id: string): ConnectionRow[] {
  if (id === 'scratch') return []
  const now = Date.now() / 1000
  return [
    { at: now - 11, host: 'api.anthropic.com', port: 443, bytes: 48_213, verdict: 'allowed' },
    { at: now - 13, host: 'registry.npmjs.org', port: 443, bytes: 1_284_002, verdict: 'allowed' },
    { at: now - 25, host: 'statsig.anthropic.com', bytes: 0, verdict: 'refused', why: 'blockedByPreset', preset: 'Claude Code' },
    { at: now - 42, host: '192.168.1.1', port: 80, bytes: 0, verdict: 'refused', why: 'privateNetwork' },
    { at: now - 70, host: 'deb.debian.org', port: 80, bytes: 9_120_448, verdict: 'allowed' },
  ]
}

const cpuModels: CpuModelOption[] = [
  { key: 'neoverse-n1', name: 'Neoverse-N1', seenIn: 'Ampere Altra, AWS Graviton2', midr: '0x413fd0c1' },
  { key: 'cortex-a76', name: 'Cortex-A76', seenIn: 'Raspberry Pi 5', midr: '0x414fd0b1' },
  { key: 'cortex-a72', name: 'Cortex-A72', seenIn: 'AWS Graviton (a1)', midr: '0x410fd083' },
  { key: 'thunderx2', name: 'ThunderX2-99xx', seenIn: 'Cavium ThunderX2', midr: '0x431f0af1' },
  { key: 'kunpeng-920', name: 'TaiShan-v110', seenIn: 'HiSilicon Kunpeng 920', midr: '0x481fd010' },
]

/** What a sample computer with 10 cores and 16 GB gives a machine. */
const SIZES: Sizes = {
  maxCores: 10, minMemoryMib: 512, maxMemoryMib: 16384, comfortableMemoryMib: 12288,
  minDiskMib: 8 * 1024, comfortableDiskMib: 460 * 1024, maxDiskMib: 2048 * 1024,
  recommended: { cores: 4, memoryMib: 4096, diskMib: 128 * 1024 },
}

/** Devices «drawn» in turn: the sample profiles' own. */
const DEVICES = ['client-a', 'personal', 'scratch']
let drawn = 0

function found(id: string): Promise<ProfileDetail> {
  const p = listed().find(x => x.id === id)
  if (!p) return Promise.reject(new CoreError({ kind: 'notFound', code: 'profileNotFound' }))
  if (remoteIds.has(id)) schedulePreviewConnect(id, 'open')
  return later(detail(p))
}

const nothing = () => later(undefined)

function boot(id: string) {
  setState(id, 'starting')
  if (remoteIds.has(id)) schedulePreviewConnect(id, 'start')
  setTimeout(() => setState(id, 'running'), BOOT_MS)
  return nothing()
}

export const previewApi: CoreApi = {
  listProfiles: () => later(listed()),
  getProfile: found,
  cpuModels: () => later(cpuModels),
  deviceChoices: () => later({
    zones: ['America/New_York', 'Asia/Singapore', 'Europe/Amsterdam', 'Europe/Berlin', 'Europe/Moscow', 'UTC'],
    locales: ['C.UTF-8', 'de_DE.UTF-8', 'en_GB.UTF-8', 'en_US.UTF-8', 'nl_NL.UTF-8', 'ru_RU.UTF-8'],
  }),
  drawDevice() {
    const d = detail(listed().find(p => p.id === DEVICES[drawn++ % DEVICES.length]) ?? listed()[0])
    return later({ device: null, resources: d.resources, view: d.device, hardware: d.hardware, sizes: SIZES, maxCores: SIZES.maxCores, maxMemoryMib: SIZES.maxMemoryMib })
  },
  createProfile: (name, _device, _resources, _exit, server, folder = null, encrypted = false, personaEnabled = false, agentsEnabled = true, _wireguardToken = null, vaultEnabled = false, runtimeMode = null) => {
    const id = name.toLowerCase().replace(/[^a-z0-9]+/g, '-') || 'profile'
    if (server) remoteIds.add(id)
    const direct = Boolean(server && (runtimeMode === 'direct_host' || server === '7a7a7a7a7a7a7a7a'))
    if (direct) directIds.add(id)
    if (encrypted && !direct) encryptedIds.add(id)
    if (personaEnabled && !direct) withPersona.add(id)
    if (agentsEnabled) withAgents.add(id)
    else withAgents.delete(id)
    if (vaultEnabled) withVault.add(id)
    const created: ProfileSummary = {
      id, name, state: 'stopped', exit: direct ? 'system' : 'none', hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 }, projects: 0, browserCap: 'notInstalled',
      location: server ? 'server' : 'local', runtimeMode: direct ? 'direct_host' : 'micro_vm', personaEnabled: personaEnabled && !direct, agentsEnabled, vaultEnabled,
      encrypted: encrypted && !direct,
      ...(folder ? { folder } : {}),
    }
    profiles = [...profiles, created]
    for (const l of listeners) l(listed())
    return later(created)
  },
  setPersonaEnabled(id, enabled) {
    if (enabled) withPersona.add(id)
    else withPersona.delete(id)
    for (const l of listeners) l(listed())
    return found(id)
  },
  setAgentsEnabled(id, enabled) {
    if (enabled) withAgents.add(id)
    else withAgents.delete(id)
    for (const l of listeners) l(listed())
    return found(id)
  },
  setVaultEnabled(id, enabled) {
    if (enabled) withVault.add(id)
    else withVault.delete(id)
    for (const l of listeners) l(listed())
    return found(id)
  },
  ...previewVaultApi(value => later(value), id => withBrowser.has(id), id => stateOf(id) === 'running'),
  ...previewTemplatesApi(value => later(value)),
  ...previewTransferApi(value => later(value), listed, name => {
    const id = name.toLowerCase().replace(/[^a-z0-9]+/g, '-') || 'session'
    withBrowser.add(id)
    withPersona.add(id)
    const created: ProfileSummary = {
      id, name, state: 'starting', exit: 'none', hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
      projects: 0, browserCap: 'ready', personaEnabled: true, encrypted: false,
    }
    profiles = [...profiles, created]
    for (const l of listeners) l(listed())
    setTimeout(() => setState(id, 'running'), BOOT_MS)
    return created
  }),
  ...previewFoldersApi(
    value => later(value),
    deletedId => {
      profiles = profiles.map(p => (p.folder === deletedId ? { ...p, folder: undefined } : p))
      for (const l of listeners) l(listed())
    },
  ),
  async setProfileFolder(profileId, folderId) {
    if (folderId !== null && !previewFolderExists(folderId)) {
      throw new CoreError({ kind: 'notFound', code: 'folderNotFound' })
    }
    const existing = profiles.find(p => p.id === profileId)
    if (!existing) throw new CoreError({ kind: 'notFound', code: 'profileNotFound' })
    const updated: ProfileSummary = folderId ? { ...existing, folder: folderId } : { ...existing, folder: undefined }
    profiles = profiles.map(p => (p.id === profileId ? updated : p))
    for (const l of listeners) l(listed())
    return later({ ...updated, projects: projectCount(profileId) })
  },
  renameProfile: found,
  setProfileAppearance(id, icon, color) {
    const nextIcon = icon && icon !== 'box' ? icon : undefined
    const nextColor = color && color !== 'default' ? color : undefined
    profiles = profiles.map(p => (p.id === id ? { ...p, icon: nextIcon, color: nextColor } : p))
    for (const l of listeners) l(listed())
    return found(id)
  },
  ...previewMetaApi({ getProfiles: () => profiles, setProfiles: next => { profiles = next; notify() }, isRemote: id => remoteIds.has(id), found, later }),
  updateDevice: found,
  updateResources: found,
  encryptProfile(id) {
    if (remoteIds.has(id)) {
      return Promise.reject(new CoreError({ kind: 'failed', code: 'encryption', params: { why: 'localUnsupported' } }))
    }
    if (stateOf(id) === 'running') {
      return Promise.reject(new CoreError({ kind: 'running', code: 'running' }))
    }
    encryptedIds.add(id)
    for (const l of listeners) l(listed())
    return found(id)
  },
  newDevice: found,
  setExit(id, exit) {
    EXITS[id] = previewExitViewOf(exit, EXITS[id])
    profiles = profiles.map(p => (p.id === id ? { ...p, exit: exit.kind } : p))
    notify()
    return found(id)
  },
  setExitPin(profileId, pin) {
    EXIT_PINS[profileId] = pin
    profiles = profiles.map(p => (p.id === profileId ? { ...p, exitDown: undefined, pinMismatch: undefined } : p))
    for (const l of listeners) l(listed())
    return found(profileId)
  },
  newTorCircuit: () => nothing(),
  parseProxyLine: () => later({ kind: 'socks5', endpoint: '1.2.3.4:1080', user: 'user', password: 'pass' }),
  chooseWireguard: found,
  setWireguardExitText: id => found(id),
  deleteProfile: nothing,
  ...previewBundleApi(value => later(value), name => {
    const id = `${name.toLowerCase().replace(/[^a-z0-9]+/g, '-') || 'imported'}-${profiles.length + 1}`
    const created: ProfileSummary = {
      id, name, state: 'stopped', exit: 'socks5', hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 }, projects: 0, browserCap: 'ready', personaEnabled: true, encrypted: false,
    }
    profiles = [...profiles, created]
    for (const l of listeners) l(listed())
    return created
  }),
  browserShow: nothing,
  browserOpen: () => later({ screen: [1920, 1080], avail: [1920, 1080], window: [0, 0, 1280, 800] }),
  browserClose: nothing,
  browserInstallVps: () => later({ status: 'installed' as const }),
  browserDock: nothing,
  browserHide: nothing,
  ...previewBrowserApi(value => later(value)),
  setBrowserInstalled(id, on) {
    if (on) { withBrowser.add(id); if (stateOf(id) === 'running' && !directIds.has(id)) browserNeedsRestart.add(id) }
    else { withBrowser.delete(id); browserNeedsRestart.delete(id) }
    for (const l of listeners) l(listed())
    return found(id)
  },
  ...previewHostBuildApi(value => later(value), found),
  ...previewComputerToolsApi(value => later(value)),
  hostPressure: () => later(previewHostPressure(listed())),
  ...previewIdleApi({ isRunning: id => stateOf(id) === 'running', isDirect: id => directIds.has(id), notify, found, later }),
  browserState: () => later({ name: 'Work', run: null, failed: null }),
  browserPaste: () => later(''),
  browserCopy: nothing,
  openView: () => Promise.reject(new CoreError({ kind: 'notRunning', code: 'notRunning' })),
  ...previewHarnessesApi(value => later(value)),
  ...previewEventsApi(value => later(value)),
  ...previewImageApi(value => later(value)),
  ...previewJournalApi(value => later(value), id => stateOf(id) === 'running'),
  ...previewFilesApi(value => later(value)),
  ...previewProcessesApi,
  ...previewPortsApi(value => later(value)),
  ...previewServersApi(value => later(value)),
  ...previewSshExitApi(value => later(value)),
  ...previewProxiesApi(value => later(value), (profileId, proxy) => {
    EXITS[profileId] = { kind: proxy.kind, endpoint: proxy.endpoint, user: proxy.user, hasPassword: proxy.hasPassword, names: proxy.names, savedProxyId: proxy.id, savedProxyName: proxy.name }
    return found(profileId)
  }),
  ...previewSecretsApi(value => later(value)),
  changePresets: async (id, changes) => {
    await later(undefined)
    changePresets(id, changes)
    return found(id)
  },
  // A project added or removed changes the count the list shows.
  ...previewProjectsApi(stateOf, value => later(value), () => { for (const l of listeners) l(listed()) }),
  checkStartResources: () => later({ ok: true, warnings: [] }),
  startMachine: boot,
  restartMachine: boot,
  stopMachine(id) { setState(id, 'stopping'); setTimeout(() => setState(id, 'stopped'), BOOT_MS); return nothing() },
  checkExit: () => nothing(),
  listConnections: (id, limit, refused) =>
    later(connections(id).filter(c => !refused || c.verdict === 'refused').slice(0, limit)),
  blockedSince: id => later(id === 'scratch' ? { count: 0 } : { count: 37, most: 'Claude Code' }),
  exitAddress: () => later({ ip: '203.0.113.7', country: 'NL' }),
  // A proxy that lets the sign-in through and refuses the APIs, as one did.
  exitReach: () => later({
    state: 'checked',
    at: Date.now() / 1000,
    hosts: [
      ['api.anthropic.com', 'refused', 'claude-code'], ['claude.ai', 'open', 'claude-code'],
      ['platform.claude.com', 'open', 'claude-code'], ['claude.com', 'open', 'claude-code'],
      ['api.openai.com', 'refused', 'codex'], ['auth.openai.com', 'timedOut', 'codex'],
      ['chatgpt.com', 'open', 'codex'],
    ].map(([host, outcome, harness]) => ({
      host, port: 443, outcome: outcome as ReachOutcome, harnesses: [harness], endpoints: [],
      detail: outcome === 'refused' ? 'the proxy answered 2 (not allowed by its rules)' : undefined,
    })),
  }),
  onExitReach: () => () => {},
  ...previewIpQualityApi(value => later(value), id => EXITS[id]?.kind ?? 'none'),
  runCheck: () => later({ ok: true, checks: 20, at: Date.now() / 1000, findings: [] }),
  profileReadyCheck(id) {
    const at = Math.floor(Date.now() / 1000)
    const offline = (EXITS[id]?.kind ?? 'none') === 'none'
    if (stateOf(id) !== 'running') {
      return later({ status: 'stopped', isolation: { state: 'stopped', leaks: 0, checks: 0 }, network: { state: offline ? 'offline' : 'skipped', reachable: 0, total: 0 }, elapsedMs: 2, at })
    }
    if (offline) {
      return later({ status: 'ready', isolation: { state: 'ok', leaks: 0, checks: 20 }, network: { state: 'offline', reachable: 0, total: 0 }, elapsedMs: 185, at })
    }
    const hosts = [
      { host: 'api.anthropic.com', port: 443, outcome: 'open' as ReachOutcome, harnesses: ['claude-code'], endpoints: [] },
      { host: 'claude.ai', port: 443, outcome: 'open' as ReachOutcome, harnesses: ['claude-code'], endpoints: [] },
    ]
    return later({ status: 'ready', isolation: { state: 'ok', leaks: 0, checks: 20 }, network: { state: 'endpoints', reachable: 2, total: 2, hosts }, elapsedMs: 312, at })
  },
  ...previewSettingsApi(value => later(value), listed, stateOf),
  ...previewSnapshotsApi(stateOf, id => encryptedIds.has(id), value => later(value)),
  clipboardText: () => navigator.clipboard.readText(),
  onProfiles(listener) { listeners.add(listener); return () => listeners.delete(listener) },
  onMachineError: () => () => {},
  onProfileConnectStep: onPreviewConnectStep,
  onConnections: () => () => {},
  onHarnesses: () => () => {},
  onBrowserState: () => () => {},
  onBrowserPage: () => () => {},
  onBrowserPoppedOut: () => () => {},
  onBrowserDock: () => () => {},
}
