/* The shapes the core hands the UI (mirrors of the desktop app's Rust structs in
   apps/desktop/src: `views.rs`, `settings.rs`, `profiles.rs`, `terminal.rs`,
   `error.rs`; `rename_all = "camelCase"`). A field renamed there is renamed here. */
import type { BrowserCap, BrowserSummary } from './browser-types'
import type { BrowserSettingsApi } from './api-types-browser'
import type { BundleApi } from './api-types-bundle'
import type { ComputerToolsApi } from './api-types-computer-tools'
import type { FilesApi } from './api-types-files'
import type { FoldersApi } from './api-types-folders'
import type { HarnessesApi, HarnessesChanged, InstallProgress } from './api-types-harnesses'
import type { HostBuildApi, HostBuildMode } from './api-types-host-build'
import type { HostPressureApi } from './api-types-pressure'
import type { IdleApi, IdleStatus, StopReason } from './api-types-idle'
import type { SecretsApi } from './api-types-secrets'
import type { JournalApi } from './api-types-journal'
import type { ConnectionRow, EntryApi, ExitInput, ExitKind, ExitPin, ExitView, PinMismatch, ProxyLineParts, ReachApi, ReachHost, SshExitApi } from './api-types-network'
import type { EventsApi } from './api-types-events'
import type { ImageApi } from './api-types-image'
import type { PortsApi, PortView } from './api-types-ports'
import type { ProcessesApi } from './api-types-processes'
import type { ProxiesApi } from './api-types-proxies'
import type { ProfileConnectStep, ProfileServerInfo, ServerMode, ServersApi } from './api-types-servers'
import type { SnapshotsApi } from './api-types-snapshots'
import type { TemplatesApi } from './api-types-templates'
import type { TransferApi } from './api-types-transfer'
import type { NativeSwipePhase } from './lib/swipe-nav'
import type { TerminalApi } from './terminal-types'

export type * from './browser-types'
export type * from './terminal-types'
export type * from './api-types-bundle'
export type * from './api-types-computer-tools'
export type * from './api-types-files'
export type * from './api-types-folders'
export type * from './api-types-harnesses'
export type * from './api-types-host-build'
export type * from './api-types-pressure'
export type * from './api-types-idle'
export type * from './api-types-network'
export type * from './api-types-journal'
export type * from './api-types-servers'
export type * from './api-types-snapshots'
export type * from './api-types-overview'
export type * from './api-types-events'
export type * from './api-types-image'
export type * from './api-types-ports'
export type * from './api-types-processes'
export type * from './api-types-proxies'
export type * from './api-types-templates'
export type * from './api-types-transfer'

export type ProfileState = 'stopped' | 'starting' | 'running' | 'stopping' | 'failed'

export type ProfileIcon =
  | 'box' | 'terminal' | 'globe' | 'code' | 'shield' | 'cpu'
  | 'flask' | 'briefcase' | 'sparkles' | 'database' | 'lock' | 'rocket'

export type ProfileColor =
  | 'default' | 'copper' | 'blue' | 'green' | 'violet' | 'amber' | 'rose' | 'cyan'

export type DeviceView = {
  hostname: string
  user: string
  /** Catalog key of the CPU model (`anclav cpus`): the one it is, or whose
   *  features an own identity has. */
  cpu: string
  /** An own identity (`MIDR_EL1`, «0x413fd0c1»); none for a catalog model. */
  midr?: string
  timezone: string
  locale: string
  mac: string
  machineId: string
  diskSerial: string
}

export type ProfileSummary = BrowserSummary & {
  /** Why its running machine's exit does not work, when it does not. */
  exitDown?: string
  /** Which hop (`entry` or `exit`) failed when `exitDown` is set (ADR 0029). */
  exitHop?: 'entry' | 'exit'
  /** Active exit pin mismatch while the network is paused fail-closed. */
  pinMismatch?: PinMismatch
  id: string
  name: string
  state: ProfileState
  /** Stopped automatically when unused (kept in sync with `stopReason === 'idle'`). */
  stoppedIdle?: boolean
  /** Automatic stop reason when stopped (`idle` or `lowBattery`). */
  stopReason?: StopReason
  /** Host battery percentage when stopped due to low battery. */
  stopBatteryPercent?: number
  /** Disables automatic idle stop for this profile (persisted, ADR 0033). */
  keepAwake?: boolean
  /** Live idle monitor snapshot while running (`undefined` when stopped or Direct VPS). */
  idle?: IdleStatus
  exit: ExitKind
  /** What its machine has; the page words it (`hardwareLine`). */
  hardware: Hardware
  /** How many projects the profile syncs. */
  projects: number
  /** Whether this profile can open pages in its own browser right now. */
  browserCap: BrowserCap
  /** How a harness install in the machine stands while it runs. */
  install?: InstallProgress
  /** Its running machine booted from an older image; a restart updates it. */
  imageOlder?: boolean
  /** Whether a running machine on a server is reached; absent for local or stopped machines. */
  reach?: 'connected' | 'unreachable'
  /** On a server that has not answered since then (seconds since 1970). */
  unreachableSince?: number
  /** Single-level folder id this profile belongs to, if any. */
  folder?: string
  /** Custom icon shown in the sidebar, overview, header and switcher. */
  icon?: ProfileIcon
  /** Custom tint colour for the profile's icon. */
  color?: ProfileColor
  /** Optional lowercase tags for filtering and organizing profiles. */
  tags?: string[]
  /** Where the machine runs (`local` or `server`) and execution runtime (`micro_vm` | `direct_host`). */
  location?: 'local' | 'server'
  runtimeMode?: ServerMode
  /** Hosting server name when `location === 'server'`. */
  serverName?: string
  diskMib?: number
  lastUsed?: number
  personaEnabled?: boolean
  agentsEnabled?: boolean
  vaultEnabled?: boolean
  /** Disk encrypted at rest (local AES-256 or server `gocryptfs`). */
  encrypted: boolean
  /** The optional components it has (ADR 0018): `["browser"]` or none. */
  components?: ComponentId[]
}

/** What a value of this computer is, when the check found it in the machine. */
export type HostValueKind =
  | 'name' | 'user' | 'home' | 'cpu' | 'maker' | 'hypervisor' | 'serial' | 'dnsServer' | 'gateway' | 'mac' | 'ip'

/** One place this computer shows through (`views.rs` `FindingView`); the page words it. */
export type Finding =
  | { kind: 'hostValue'; what: HostValueKind; value: string }
  | { kind: 'hostDiskSize' }
  | { kind: 'hostFolder' }
  | { kind: 'cpuModel'; seen: string | null; profile: string }
  | { kind: 'midr'; seen: string | null; profile: string }
  | { kind: 'cpuFeatures'; model: string; seen: string | null }
  | { kind: 'ipv6' }
  | { kind: 'dmi'; text: string }

export type PrivacyCheck = {
  ok: boolean
  checks: number
  /** Seconds since the Unix epoch. */
  at: number
  findings: Finding[]
}

export type ReadyStatus = 'ready' | 'warn' | 'fail' | 'stopped'

export type IsolationView = {
  state: 'ok' | 'fail' | 'stopped'
  leaks: number
  checks: number
  findings?: Finding[]
}

export type NetworkReadyState =
  | 'endpoints' | 'offline' | 'exitVerified' | 'skipped' | 'tunnel' | 'tor' | 'elsewhere' | 'exitDown'

export type NetworkReadyView = {
  state: NetworkReadyState
  reachable: number
  total: number
  why?: string
  hosts?: ReachHost[]
}

export type ReadyCheckView = {
  status: ReadyStatus
  isolation: IsolationView
  network: NetworkReadyView
  elapsedMs: number
  /** Seconds since the Unix epoch. */
  at: number
}

/** One harness's no-telemetry preset: on, it sets the tool's opt-out variables
 *  in the machine and refuses its telemetry hosts at the exit. */
export type PresetView = { id: string; title: string; on: boolean }

export type PrivacyView = {
  presets: PresetView[]
  /** Hosts the person refuses besides the presets'. */
  blocked: BlockedHostView[]
}

/** A host on the person's list: `name` as kept (sent back to unblock it),
 *  `shown` in its own script, for reading only. */
export type BlockedHostView = { name: string; shown: string }

export type PresetChange =
  | { kind: 'set'; preset: string; on: boolean }
  | { kind: 'block'; host: string }
  | { kind: 'unblock'; host: string }

/** An optional component of a profile (`domain::Component`). */
export type ComponentId = 'browser'

export type ProfileDetail = ProfileSummary & ProfileServerInfo & {
  device: DeviceView
  resources: Resources
  exitView: ExitView
  /** Fail-closed lock on the observed exit IP or country. */
  exitPin: ExitPin
  /** The optional components it has (ADR 0018): applied at next start. */
  components: ComponentId[]
  /** SSH config host alias for agent apps (`anclav-<id>`). */
  sshAlias: string
  /** Whether Anclav manages `~/.ssh/config` host entries. */
  sshConfigEnabled: boolean
  /** Where the machine runs (`local` or `server`). */
  location: 'local' | 'server'
  /** Name of the server hosting this profile when `location === 'server'`. */
  serverName?: string
  /** Whether this local profile opts into the host build bridge (ADR 0030). */
  hostBuildEnabled: boolean
  /** Host build bridge mode for this local profile (`off`, `restricted`, or `full`). */
  hostBuildMode: HostBuildMode
  /** The device, exit or components changed since the machine booted. */
  stale: boolean
  /** The exit changed since boot; traffic keeps using the one it started with. */
  exitChanged: boolean
  /** Started by an older version of Anclav: a restart brings it up to date. */
  outdated: boolean
  /** Why the machine failed, when it says: a code the page words. */
  error?: CoreErrorData
  /** The last privacy check since the machine started, if any. */
  check?: PrivacyCheck
  privacy: PrivacyView
  /** The sizes the device may take now. */
  sizes: Sizes
  /** Values of this computer the change just saved gave the device (its login
   *  name as the user). */
  namesHost?: Finding[]
  /** Live listening/forwarded ports merged with saved pinned ports (ADR 0023). */
  ports?: PortView[]
  /** Optional user-written notes for this profile. */
  notes?: string
  /** Non-fatal post-commit cleanup warnings (e.g. leftover unencrypted files). */
  cleanupWarnings?: string[]
}

/** The sizes a device may take now (`views.rs` `SizesView`). */
export type Sizes = {
  maxCores: number
  minMemoryMib: number
  maxMemoryMib: number
  /** The memory a machine takes without slowing the computer down: more is
   *  allowed, with a warning. */
  comfortableMemoryMib: number
  minDiskMib: number
  /** The free space of the computer's disk less a margin: a larger disk is
   *  allowed (it is sparse), with a warning. */
  comfortableDiskMib: number
  /** The whole disk of the computer. */
  maxDiskMib: number
  /** Hardware-aware recommended defaults for this host (`Resources::recommended`). */
  recommended?: Resources
}

export type DeviceChoices = { zones: string[]; locales: string[] }

/** `midr`: its identity (`MIDR_EL1`, «0x413fd0c1»). */
export type CpuModelOption = { key: string; name: string; seenIn: string; midr: string }

/** A drawn device: `device` goes back as it is to make the profile; the page words the rest and clamps presets to host limits. */
export type DrawnDevice = { device: unknown; resources: Resources; view: DeviceView; hardware: Hardware; sizes?: Sizes; maxCores: number; maxMemoryMib: number }

/** What the presets and the profile's own list refused over a while; `most`:
 *  what refused the most, a harness by name or a host. */
export type BlockedCount = { count: number; most?: string }

/** Where the exit is: its address and country, or why that is not known (a
 *  code the page words) with what happened, in English, to copy. */
export type ExitAddress = { ip?: string; country?: string; city?: string; why?: string; detail?: string }

/** What the computer really gives a profile's machine. */
export type Resources = { cores: number; memoryMib: number; diskMib: number }

/** A machine's CPU model (its name; empty for an own identity), cores, memory. */
export type Hardware = { cpu: string; cores: number; memoryMib: number }

/** A change to a profile's device: only the fields given change. */
export type DeviceChange = Partial<{
  hostname: string
  user: string
  cpu: string
  /** An own identity in hex; empty: the model's own again. */
  midr: string
  timezone: string
  locale: string
}>

import type { AppSettingsApi, StartResourceCheck } from './api-types-settings'
import type { ProfileVaultApi } from './api-types-vault'
import type { CoreErrorData, MachineError } from './core-error-types'
import type { ProjectsApi } from './project-types'

export type { CoreErrorCode, CoreErrorData, CoreErrorField, CoreErrorKind, MachineError } from './core-error-types'
export type * from './project-types'
export type * from './api-types-secrets'
export type * from './api-types-settings'
export type * from './api-types-vault'

/** Everything the UI asks of the core (`api.ts`; the sample data in `api-preview.ts`). */
export type CoreApi = AppSettingsApi & HarnessesApi & HostBuildApi & HostPressureApi & IdleApi<ProfileDetail> & FilesApi & FoldersApi & TemplatesApi & TransferApi & ServersApi & SnapshotsApi & ReachApi & EntryApi & SshExitApi & SecretsApi & TerminalApi & JournalApi
  & BrowserSettingsApi & BundleApi<ProfileSummary> & ComputerToolsApi & ProcessesApi & EventsApi & ImageApi & PortsApi & ProxiesApi & ProjectsApi & ProfileVaultApi & {
  listProfiles(): Promise<ProfileSummary[]>
  setProfileFolder(profileId: string, folderId: string | null): Promise<ProfileSummary>
  getProfile(id: string): Promise<ProfileDetail>
  cpuModels(): Promise<CpuModelOption[]>
  /** The time zones and languages a device can take: what the guest image has. */
  deviceChoices(): Promise<DeviceChoices>
  drawDevice(): Promise<DrawnDevice>
  /** `server`: a server whose check passed; null: this computer. */
  createProfile(name: string, device: unknown, resources: Resources, exit: 'none' | 'system' | 'tor', server: string | null, folder?: string | null, encrypted?: boolean, personaEnabled?: boolean, agentsEnabled?: boolean, wireguardToken?: string | null, vaultEnabled?: boolean, runtimeMode?: ServerMode | null): Promise<ProfileSummary>
  setPersonaEnabled(id: string, enabled: boolean): Promise<ProfileDetail>
  setAgentsEnabled(id: string, enabled: boolean): Promise<ProfileDetail>
  setVaultEnabled(id: string, enabled: boolean): Promise<ProfileDetail>
  renameProfile(id: string, name: string): Promise<ProfileDetail>
  setProfileAppearance(id: string, icon: ProfileIcon | null, color: ProfileColor | null): Promise<ProfileDetail>
  setProfileMeta(id: string, notes: string | null, tags: string[]): Promise<ProfileDetail>
  /** `accounts`: the AI agents' other accounts too (ADR 0037). */
  cloneProfile(id: string, name?: string | null, accounts?: boolean): Promise<ProfileSummary>
  updateDevice(id: string, change: DeviceChange): Promise<ProfileDetail>
  updateResources(id: string, resources: Resources): Promise<ProfileDetail>
  /** Converts an existing stopped local profile to AES-256 disk encryption in place. */
  encryptProfile(id: string): Promise<ProfileDetail>
  /** Another machine: names, CPU and identifiers drawn anew, from its next start. */
  newDevice(id: string): Promise<ProfileDetail>
  setExit(id: string, exit: ExitInput): Promise<ProfileDetail>
  /** Updates the profile's fail-closed exit IP / country lock (applied live if running). */
  setExitPin(profileId: string, pin: ExitPin): Promise<ProfileDetail>
  /** Rotates the running Tor profile's circuit isolation token live for a fresh exit IP. */
  newTorCircuit(id: string): Promise<void>
  /** Binds a saved proxy from the shared library to this profile. */
  bindSavedProxy(profileId: string, proxyId: string): Promise<ProfileDetail>
  /** Reads one pasted line (`socks5://user:pass@host:port`, `host:port:user:pass`, …). */
  parseProxyLine(line: string): Promise<ProxyLineParts>
  /** Asks for a WireGuard .conf; `null` when the person closed the panel. */
  chooseWireguard(id: string): Promise<ProfileDetail | null>
  /** Parses pasted WireGuard .conf text on the host and sets it as the profile's exit. */
  setWireguardExitText(id: string, text: string): Promise<ProfileDetail>
  deleteProfile(id: string): Promise<void>
  /** Installs the browser or removes it, its data in the machine deleted with
   *  `forgetData`; the machine gets or loses it at its next start. */
  setBrowserInstalled(id: string, on: boolean, forgetData: boolean): Promise<ProfileDetail>
  /** Enables or disables the opt-in host build bridge for a local profile (ADR 0030). */
  setHostBuildEnabled(id: string, enabled: boolean): Promise<ProfileDetail>
  /** Sets the host build bridge mode of a local profile. A running machine that takes it only
   *  on a restart answers `restartNeeded`, nothing saved; `restart` (agreed): saved, restarted. */
  setHostBuildMode(id: string, mode: HostBuildMode, restart?: boolean): Promise<ProfileDetail>
  /** Presets on or off, own hosts added or removed, «seen»; applies on the next start. */
  changePresets(id: string, changes: PresetChange[]): Promise<ProfileDetail>
  /** Checks local host RAM and disk space before starting a local machine. */
  checkStartResources(id: string): Promise<StartResourceCheck>
  /** Returns at once; the outcome comes through `onProfiles` / `onMachineError`. */
  startMachine(id: string): Promise<void>
  stopMachine(id: string): Promise<void>
  /** Stop, then start (shown as starting): a machine started by an older Anclav comes up on this one. */
  restartMachine(id: string): Promise<void>
  /** Has the running machine check its exit again; a change comes through `onProfiles`. */
  checkExit(id: string): Promise<void>
  /** The newest `limit` connections (`refused`: refusals alone), newest first. */
  listConnections(id: string, limit: number, refused: boolean): Promise<ConnectionRow[]>
  /** What the presets and the profile's own list refused since `since` (a local
   *  midnight, in seconds since the Unix epoch). */
  blockedSince(id: string, since: number): Promise<BlockedCount>
  /** Where the running machine's exit is: what it found as it started, or
   *  (`again`) one more request through the exit; `null` while it is stopped. */
  exitAddress(id: string, again: boolean): Promise<ExitAddress | null>
  runCheck(id: string): Promise<PrivacyCheck>
  profileReadyCheck(id: string): Promise<ReadyCheckView>
  /** The menu's «Close» (⌘W): the focused pane of the main window's right panel closes. */
  onClosePane(listener: () => void): () => void
  /** A menu item that is one of the page's own actions (`settings.open`, `profile.settings`; `profile`: from its browser window). */
  onMenuAction(listener: (payload: { action: string; profile?: string }) => void): () => void
  /** Native macOS trackpad scroll-wheel phase transitions for 0 ms swipe navigation. */
  onSwipePhase(listener: (phase: NativeSwipePhase) => void): () => void
  /** Every change of the profile list (states included); returns «stop listening». */
  onProfiles(listener: (profiles: ProfileSummary[]) => void): () => void
  onMachineError(listener: (error: MachineError) => void): () => void
  /** Live connection / startup steps for remote profiles (`profile-connect-step`). */
  onProfileConnectStep(listener: (step: ProfileConnectStep) => void): () => void
  /** A profile's harnesses after its automatic updates changed something. */
  onHarnesses(listener: (change: HarnessesChanged) => void): () => void
  /** A profile's connection log changed (its machine connected somewhere). */
  onConnections(listener: (id: string) => void): () => void
}
