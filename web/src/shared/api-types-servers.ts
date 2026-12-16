/* The person's servers (ADR 0019; `apps/desktop/src/servers.rs`). */
import type { ExitInput, ExitView } from './api-types-network'

/** What keeps machines from running on a server. */
export type ServerProblem = 'notLinux' | 'arch' | 'noKvm' | 'kvmDenied' | 'noSystemdUser' | 'lowDisk' | 'noLinger'

/** Execution mode on a remote Linux server (ADR 0032). */
export type ServerMode = 'micro_vm' | 'direct_host'

export type ServerHealth = {
  state: 'unchecked' | 'unreachable' | 'checked'
  /** Which part of the way failed: the route (the proxy) or the server. */
  hop: 'route' | 'server' | null
  /** ssh's or the proxy's words. */
  reason: string | null
  facts: {
    os: string
    machine: string
    kernel: string
    /** Trimmed kernel release string (`uname -r`), or null when absent. */
    kernelVersion?: string | null
    /** Whether this server supports custom ARM64 KVM `MIDR_EL1` identity (`Linux >= 6.15` on `arm64`). */
    supportsCpuSpoof: boolean
    kvm: 'usable' | 'denied' | 'missing'
    freeGib: number | null
    systemdUser: boolean
    gocryptfs: boolean
    /** Swap is on there: the machines' memory may be written to its disk. */
    swap: boolean
    /** The server part's version in place there; null before an install. */
    part: string | null
  } | null
  problems: ServerProblem[]
}

export type ServerView = {
  id: string
  name: string
  host: string
  port: number
  user: string
  /** Whether this server logs in as `root` (machines can run as root or via a dedicated `anclav` user). */
  isRoot: boolean
  /** Names of profiles hosted on this server. */
  profiles: string[]
  /** Default runtime mode chosen for new profiles (`micro_vm` or `direct_host`). */
  defaultMode?: ServerMode | null
  /** Whether this server supports full KVM microVMs. */
  supportsMicroVm?: boolean
  /** Whether this server supports Direct VPS mode (1 VPS = 1 profile, no `/dev/kvm`). */
  supportsDirectHost?: boolean
  /** Whether any profile hosted on this server currently runs in `DirectHost` mode. */
  hasDirectProfile?: boolean
  /** Problems that block Direct VPS mode (separate from KVM problems). */
  directProblems?: ServerProblem[]
  /** A key pair's name in ~/.ssh; null for a key in the Keychain. */
  ownKey: string | null
  /** A Keychain key's public half, for the server's authorized_keys. */
  publicKey: string | null
  /** How the app reaches it: `system` is directly. */
  route: ExitView
  autoStart: boolean
  health: ServerHealth
  /** New profiles may live there. */
  usable: boolean
  /** The server part may be installed (or updated) there now. */
  installable: boolean
  /** The host key pinned at the first connection (`ssh-ed25519 SHA256:…`). */
  hostKey?: string
}

/** Where a server part's install is (`server-install`). */
export type ServerInstallEvent = {
  id: string
  step: 'checking' | 'uploading' | 'unpacking' | 'installing'
  sent: number
  total: number
}

/** A server with `autoStart` disabled rebooted while machines were running on it. */
export type ServerRestartNotice = {
  serverId: string
  serverName: string
  profileIds: string[]
}

/** Public summary of a WireGuard `.conf` parsed on the host (never carries private keys). */
export type PickedWireGuardView = {
  token: string
  endpoint: string
  address: string
}

/** A route as the page sends it: `system` (directly), `http`, `socks5`, or `wireguard` (by opaque host token). */
export type RouteInput = ExitInput | { kind: 'wireguard'; token: string }

/** A remote SSH host discovered from the user's `~/.ssh/config`. */
export type DiscoveredSshHostView = {
  alias: string
  host: string
  port: number
  user: string | null
}

export type NewServer = {
  name: string
  host: string
  port: number
  user: string
  /** A key pair's name in ~/.ssh; null: a new key in the Keychain. */
  ownKey: string | null
  route: RouteInput
}

export type ServerKeyUpdate =
  | { kind: 'keep' }
  | { kind: 'own'; name: string }
  | { kind: 'generate' }

export type UpdateServer = {
  name: string
  host: string
  port: number
  user: string
  key: ServerKeyUpdate
}

export type ServersApi = {
  listServers(): Promise<ServerView[]>
  /** Remote hosts found in `~/.ssh/config` that are not yet added as servers. */
  discoverSshServers(): Promise<DiscoveredSshHostView[]>
  /** Key pairs in ~/.ssh, by name. */
  ownKeys(): Promise<string[]>
  addServer(server: NewServer): Promise<ServerView>
  updateServer(id: string, server: UpdateServer): Promise<ServerView>
  checkServer(id: string): Promise<ServerView>
  removeServer(id: string): Promise<void>
  setServerAutoStart(id: string, on: boolean): Promise<ServerView>
  setServerRoute(id: string, route: RouteInput): Promise<ServerView>
  /** Opens a `.conf` picker on the host for a new server; `null` when cancelled. */
  pickServerWireguard(): Promise<PickedWireGuardView | null>
  /** Parses pasted `.conf` text on the host and holds it under a short-lived token. */
  parseWireguardText(text: string): Promise<PickedWireGuardView>
  /** Opens a `.conf` picker on the host and sets an existing server's route; `null` when cancelled. */
  chooseServerWireguard(id: string): Promise<ServerView | null>
  /** Installs or updates the server part; progress comes as `onServerInstall`. */
  installServer(id: string): Promise<ServerView>
  /** Takes the server part off the server; its profiles' folders stay. */
  uninstallServer(id: string): Promise<ServerView>
  /** Creates the dedicated `anclav` user on a `root` server, installs its key, and switches login to `anclav`. */
  setupServerUser(id: string): Promise<ServerView>
  onServerInstall(listener: (event: ServerInstallEvent) => void): () => void
  /** Servers that rebooted with `autoStart` off while machines were running. */
  serverRestarts(): Promise<ServerRestartNotice[]>
  /** Starts every wanted profile recorded before the reboot on `serverId`. */
  startServerWanted(serverId: string): Promise<ServerRestartNotice[]>
  /** Dismisses the manual-restart notice for `serverId`. */
  dismissServerRestart(serverId: string): Promise<ServerRestartNotice[]>
  onServerRestarts(listener: (notices: ServerRestartNotice[]) => void): () => void
}
