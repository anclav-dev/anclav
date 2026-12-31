/* The profile's network exit as the core shows it and the page sends it (mirrors
   of the desktop app's exit views; `rename_all = "camelCase"`), and whether
   it lets the agents through (`apps/desktop/src/reach.rs`). */
import type { CoreErrorData } from './core-error-types'

export type ExitKind = 'none' | 'system' | 'http' | 'socks5' | 'wireguard' | 'tor' | 'ssh'

/** Fail-closed exit lock mode (`crates/domain/src/exit_pin.rs`). */
export type ExitPinMode = 'off' | 'ip' | 'country'

/** Optional fail-closed lock on the observed exit IP or ISO-2 country. */
export type ExitPin =
  | { mode: 'off' }
  | { mode: 'ip'; expected?: string }
  | { mode: 'country'; expected?: string }

/** Active exit pin mismatch reported while the machine's network is paused. */
export type PinMismatch = {
  mode: 'ip' | 'country'
  expected: string
  observed: string
}

/** Who resolves site names for a proxy exit. */
export type ProxyNames = 'proxy' | 'host'

/** Public view of an SSH proxy exit (`crates/domain`, `apps/desktop`). Never carries private key or passphrase. */
export interface SshExitView {
  jump?: Omit<SshExitView, 'jump' | 'names'>
  host: string
  port: number
  user: string
  hostKey: string
  fingerprint: string
  names: ProxyNames
  hasPassphrase: boolean
}

/** Result of probing an SSH server's public host key for explicit TOFU confirmation. */
export interface ProbedSshHostKeyView {
  keyType: string
  hostKey: string
  fingerprint: string
}

/** Public connection metadata prefilled from a saved remote server. The exit's key is made for it
 *  and allowed on that server for tunnels only when it is saved; no key crosses IPC. */
export interface ServerSshPrefillView {
  serverId: string
  host: string
  port: number
  user: string
  hostKey?: string | null
  fingerprint?: string | null
}

/** A private key picked from a file for an SSH exit: it stays in Rust; the
 *  page holds the token a save sends for it and the file's name. */
export type PickedSshKey = { token: string; label: string }

/** Whose SSH exit a host key is probed for: an existing profile, or a new one's server. */
export type SshJumpInput = { host: string; user: string; hostKey: string }
  & Pick<ExitInput, 'port' | 'privateKey' | 'privateKeyToken' | 'passphrase' | 'clearPassphrase'>
export type SshProbeFrom = { suppliedKey?: string, jump?: SshJumpInput, profileId?: string, serverId?: string }

/** Native SSH proxy exit helper commands (`apps/desktop/src/exits.rs`). */
export type SshExitApi = {
  /** Probes an SSH host's public host key for explicit TOFU confirmation before saving,
   *  from where the exit's tunnel will connect: the profile's (`profileId`), or a new
   *  profile's server (`serverId`); refused while the profile's entry hop is on. */
  probeSshExitHostKey(host: string, port: number, from?: SshProbeFrom): Promise<ProbedSshHostKeyView>
  /** Opens a native file dialog to pick an OpenSSH/PEM private key file, kept
   *  in Rust behind a token; `null` if cancelled. */
  pickSshExitKeyFile(): Promise<PickedSshKey | null>
  /** Returns public SSH connection fields from a saved server so its key stays inside Rust. */
  serverSshExitPrefill(serverId: string): Promise<ServerSshPrefillView>
}

/** The profile's network exit as the UI may show it: never a password or key. */
export type ExitView = {
  kind: ExitKind
  /** host:port of a proxy, or the WireGuard endpoint. */
  endpoint?: string
  user?: string
  /** A proxy password is saved (it is never sent to the page). */
  hasPassword: boolean
  names?: ProxyNames
  /** WireGuard: the address inside the tunnel. */
  address?: string
  /** Shared proxy library id when the profile references a saved proxy. */
  savedProxyId?: string
  /** Optional name of the referenced saved proxy. */
  savedProxyName?: string
  /** Optional Tor bridge lines when `kind === 'tor'`. */
  bridges?: string[]
  /** Public SSH exit fields when `kind === 'ssh'`. */
  ssh?: SshExitView
}

/** A network exit as the page sends it. An empty password keeps the saved one. */
export type ExitInput = {
  jump?: SshJumpInput
  kind: Exclude<ExitKind, 'wireguard'>
  endpoint?: string
  user?: string
  password?: string
  names?: ProxyNames
  bridges?: string[]
  host?: string
  port?: number
  hostKey?: string
  privateKey?: string
  /** A key picked from a file (`pickSshExitKeyFile`). */
  privateKeyToken?: string
  passphrase?: string
  clearPassphrase?: boolean
  fromServerId?: string
}

/** A pasted proxy line read: no `kind` when it names no type (the chosen one stays). */
export type ProxyLineParts = {
  kind?: 'http' | 'socks5' | null
  endpoint: string
  user?: string | null
  password?: string | null
}

/** How the exit answered for one host the agents need (ADR 0022). */
export type ReachOutcome = 'open' | 'refused' | 'unreachable' | 'timedOut' | 'notResolved' | 'exitDown'

export type ReachHost = {
  host: string
  port: number
  outcome: ReachOutcome
  /** The network's code when the exit itself is down. */
  why?: string
  /** The proxy's own answer, in English, to copy. */
  detail?: string
  /** The harnesses (ids) and endpoints (names) that need it. */
  harnesses: string[]
  endpoints: string[]
}

/** Whether the exit lets the agents through: `checked` with each host; not
 *  asked with no exit, through a tunnel or for a machine on a server. */
export type ExitReach = {
  state: 'checking' | 'checked' | 'noExit' | 'tunnel' | 'tor' | 'elsewhere' | 'failed'
  hosts?: ReachHost[]
  /** Seconds since the Unix epoch. */
  at?: number
  error?: CoreErrorData
}

export type IpQualityVerdict = 'cleanIsp' | 'datacenter' | 'highRisk'

export type IpQualityNetworkType = 'isp' | 'datacenter' | 'mobile' | 'tor' | 'unknown'

export type IpQualityProviderId =
  | 'ipapiIs' | 'proxycheck' | 'ipinfo' | 'ipwhoIs' | 'ipqs' | 'ipdata' | 'abuseipdb'

export type IpQualityByokProvider = 'ipqs' | 'ipdata' | 'abuseipdb'

export type IpQualityProviderStatus = 'ok' | 'rateLimited' | 'timedOut' | 'invalidKey' | 'error'

export type IpQualityFlags = {
  datacenter: boolean
  vpn: boolean
  proxy: boolean
  tor: boolean
  abuser: boolean
  mobile: boolean
}

export type IpQualityGeoConsistency = {
  countries: string[]
  timezones: string[]
  countryMismatch: boolean
  timezoneMismatch: boolean
}

export type IpQualityProviderObservation = {
  provider: IpQualityProviderId
  status: IpQualityProviderStatus
  ip?: string
  country?: string
  timezone?: string
  asn?: string
  org?: string
  networkType?: IpQualityNetworkType
  riskScore?: number
  flags: IpQualityFlags
  error?: string
}

export type IpQualityReport = {
  ip: string
  verdict: IpQualityVerdict
  networkType: IpQualityNetworkType
  riskScore: number
  country?: string
  timezone?: string
  asn?: string
  org?: string
  flags: IpQualityFlags
  consistency: IpQualityGeoConsistency
  providers: IpQualityProviderObservation[]
}

export type IpQualityKeysStatus = {
  ipqs: boolean
  ipdata: boolean
  abuseipdb: boolean
}

export type ReachApi = {
  /** The last check, kept in memory (`again`: a new one, waited for); `null` before the first. */
  exitReach(id: string, again: boolean): Promise<ExitReach | null>
  /** A check began or ended (after a save, a start, an install). */
  onExitReach(listener: (change: { id: string; reach: ExitReach }) => void): () => void
  /** On-demand IP reputation check through the profile's exit (fail-closed, no VM needed). */
  checkProfileIpQuality(id: string): Promise<IpQualityReport>
  /** On-demand IP reputation check through a saved proxy from the library. */
  checkSavedProxyIpQuality(proxyId: string): Promise<IpQualityReport>
  /** Boolean presence status of optional BYOK API keys in `vault.enc` (never raw values). */
  ipQualityKeysStatus(): Promise<IpQualityKeysStatus>
  /** Saves or clears one BYOK IP reputation API key in encrypted `vault.enc`. */
  setIpQualityKey(provider: IpQualityByokProvider, key: string | null): Promise<IpQualityKeysStatus>
}

/** Entry hop kind hiding this computer's IP from the exit proxy provider (ADR 0029). */
export type ConnectionRow = {
  /** Seconds since the Unix epoch. */
  at: number
  host: string
  /** None for a name lookup. */
  port?: number
  bytes: number
  /** Allowed out; refused here; failed at the exit. */
  verdict: 'allowed' | 'refused' | 'failed'
  /** Why it did not go out: the network's code (`shared/network-words.ts`). */
  why?: string
  /** The harness whose preset refused it. */
  preset?: string
  /** Which hop (`entry` or `exit`) failed when known (ADR 0029). */
  hop?: 'entry' | 'exit'
}

export type EntryKind = 'off' | 'http' | 'socks5' | 'tor' | 'wireguard' | 'sshServer'

/** Public view of an entry hop route (never carries passwords or private keys). */
export type EntryRouteView = {
  kind: EntryKind
  endpoint?: string
  user?: string
  hasPassword: boolean
  port?: number
  address?: string
  serverId?: string
}

/** Entry hop route sent to the core; an empty password keeps the saved one for the same user. */
export type EntryRouteInput = {
  /** `saved`: a proxy of the person's list (`proxyId`), copied into the hop. */
  kind: Exclude<EntryKind, 'wireguard'> | 'saved'
  endpoint?: string
  user?: string
  password?: string
  port?: number
  serverId?: string
  proxyId?: string
}

export type EntryOverrideMode = 'inherit' | 'off' | 'custom'

export type EntryOverrideView = {
  mode: EntryOverrideMode
  custom?: EntryRouteView
  effective: EntryRouteView
}

export type EntryOverrideInput = {
  mode: EntryOverrideMode
  custom?: EntryRouteInput
}

export type EntryApi = {
  getDefaultEntry(): Promise<EntryRouteView>
  setDefaultEntry(entry: EntryRouteInput): Promise<EntryRouteView>
  chooseDefaultEntryWireguard(): Promise<EntryRouteView | null>
  setDefaultEntryWireguardText(text: string): Promise<EntryRouteView>
  getProfileEntry(id: string): Promise<EntryOverrideView>
  setProfileEntry(id: string, entry: EntryOverrideInput): Promise<EntryOverrideView>
  chooseProfileEntryWireguard(id: string): Promise<EntryOverrideView | null>
  setProfileEntryWireguardText(id: string, text: string): Promise<EntryOverrideView>
}
