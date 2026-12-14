/* The profile's network exit as the core shows it and the page sends it (mirrors
   of the desktop app's exit views; `rename_all = "camelCase"`), and whether
   it lets the agents through (`apps/desktop/src/reach.rs`). */
import type { CoreErrorData } from './core-error-types'

export type ExitKind = 'none' | 'system' | 'http' | 'socks5' | 'wireguard' | 'tor'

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
}

/** A network exit as the page sends it. An empty password keeps the saved one. */
export type ExitInput = {
  kind: Exclude<ExitKind, 'wireguard'>
  endpoint?: string
  user?: string
  password?: string
  names?: ProxyNames
  bridges?: string[]
}

/** A pasted proxy line read: no `kind` when it names no type (the chosen one stays). */
export type ProxyLineParts = { kind?: 'http' | 'socks5'; endpoint: string; user?: string; password?: string }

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

export type ReachApi = {
  /** The last check, kept in memory (`again`: a new one, waited for); `null` before the first. */
  exitReach(id: string, again: boolean): Promise<ExitReach | null>
  /** A check began or ended (after a save, a start, an install). */
  onExitReach(listener: (change: { id: string; reach: ExitReach }) => void): () => void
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
  kind: Exclude<EntryKind, 'wireguard'>
  endpoint?: string
  user?: string
  password?: string
  port?: number
  serverId?: string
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
