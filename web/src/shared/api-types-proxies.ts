/* Wire shapes for the shared proxy library (`apps/desktop/src/proxies.rs`,
   `proxy_views.rs`; `rename_all = "camelCase"`). Passwords are never returned
   from the core. */
import type { CoreErrorData } from './core-error-types'
import type { ProxyNames } from './api-types-network'

export type ProxyKind = 'http' | 'socks5'

export type ProxyProtocolChoice = 'auto' | ProxyKind

export type ProbeProxyProtocolResult = {
  result: 'socks5' | 'http' | 'unreachable' | 'entryDown'
  why?: string
  fromScheme: boolean
}

export type DetectedLocalProxyView = {
  kind: ProxyKind
  endpoint: string
  port: number
  appHint: string
  requiresAuth: boolean
  rttMs: number
  savedProxyId?: string
}

export type ProxyCheckView = {
  ip?: string
  country?: string
  rttMs: number
  ok: boolean
  why?: string
  /** Seconds since the Unix epoch. */
  checkedAt: number
}

export type SavedProxyView = {
  id: string
  name?: string
  kind: ProxyKind
  endpoint: string
  user?: string
  hasPassword: boolean
  names: ProxyNames
  lastCheck?: ProxyCheckView
  profileCount: number
  profiles: string[]
}

export type SaveProxyInput = {
  id?: string
  name?: string
  kind: ProxyKind
  endpoint: string
  user?: string
  password?: string
  names?: ProxyNames
}

export type BulkEntryView = {
  key: string
  lineNumber: number
  kind: ProxyKind
  endpoint: string
  user?: string
  hasPassword: boolean
  alreadySaved: boolean
}

export type BulkInvalidView = {
  lineNumber: number
  error: CoreErrorData
}

export type BulkParseView = {
  entries: BulkEntryView[]
  duplicates: number
  existingDuplicates: number
  invalid: BulkInvalidView[]
  truncated: number
}

export type BulkImportResultView = {
  updated?: SavedProxyView[]
  added: SavedProxyView[]
  skippedDuplicates: number
}

export type ProxyCheckEvent = {
  runId?: number
  id: string
  check: ProxyCheckView
}

export type ProxyExportFormat =
  | 'url'
  | 'hostPortUserPass'
  | 'userPassAtHostPort'
  | 'hostPortAtUserPass'
  | 'curl'
  | 'json'

export type ProxyExportResult = {
  /** Whether the copied string contains a password and auto-clears from clipboard. */
  ephemeral: boolean
}

export type ProxyPasswordTarget =
  | { kind: 'savedProxy'; proxyId: string }
  | { kind: 'profile'; profileId: string }

export type ProxiesApi = {
  listProxies(): Promise<SavedProxyView[]>
  saveProxy(input: SaveProxyInput): Promise<SavedProxyView>
  deleteProxy(id: string, detach: boolean): Promise<void>
  /** Checked through the entry hop: `profileId`'s own when the check is for its exit, else the default. */
  checkProxies(ids: string[], profileId?: string): Promise<SavedProxyView[]>
  /** Probes SOCKS5 vs HTTP CONNECT through the effective entry hop (fail-closed, zero credentials). */
  probeProxyProtocol(line: string, profileId?: string): Promise<ProbeProxyProtocolResult>
  /** Scans curated local VPN/proxy loopback ports on 127.0.0.1 without sending credentials. */
  detectLocalProxies(): Promise<DetectedLocalProxyView[]>
  parseProxyList(text: string, defaultKind: ProxyKind): Promise<BulkParseView>
  checkProxyList(text: string, defaultKind: ProxyKind, runId?: number): Promise<ProxyCheckEvent[]>
  importProxyList(
    text: string,
    defaultKind: ProxyKind,
    onlyKeys?: string[],
    checks?: Record<string, ProxyCheckView>,
    replacePasswords?: boolean,
  ): Promise<BulkImportResultView>
  copyProxyExport(id: string, format: ProxyExportFormat): Promise<ProxyExportResult>
  copyProxyPassword(target: ProxyPasswordTarget): Promise<void>
  onProxyCheck(listener: (event: ProxyCheckEvent) => void): () => void
}
