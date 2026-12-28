/* Shared proxy protocol resolution (`Auto | SOCKS5 | HTTP`):
   1. An explicit scheme in the URL (`http://`, `socks5://`, `socks5h://`, `socks://`) ALWAYS wins.
   2. An explicit selector choice (`socks5` or `http`) is used directly.
   3. `auto` probes SOCKS5 vs HTTP strictly through the effective entry hop
      (fail-closed, zero credentials sent) and never silently defaults to SOCKS5.
   4. For entry-hop / server-route pickers (`forEntryHop`), loopback hosts skip
      remote probing and ask the person to pick SOCKS5 or HTTP directly, and
      `entryDown` always includes the manual recovery hint. */
import { api, type ProxyKind, type ProxyProtocolChoice } from './api'
import { t } from './i18n'
import { whyWords } from './network-words'

const EXPLICIT_SCHEME_RE = /^(socks5h?|socks|http):\/\//i
const VPN_CLIENT_URI_RE = /^(vless|vmess|trojan|hysteria2|hy2|ss|tuic|vpn):\/\//i

/** Returns the explicit scheme in `text`, if any (`socks5`, `socks5h`, `socks`, or `http`). */
export function explicitProxyScheme(text: string): ProxyKind | null {
  const m = EXPLICIT_SCHEME_RE.exec(text.trim())
  if (!m) return null
  return m[1].toLowerCase() === 'http' ? 'http' : 'socks5'
}

/** Returns the VPN client URI scheme if `text` is a VPN share link rather than an HTTP/SOCKS5 proxy. */
export function vpnClientUriScheme(text: string): string | null {
  const m = VPN_CLIENT_URI_RE.exec(text.trim())
  return m ? m[1].toLowerCase() : null
}

/** True when `endpoint` (`host:port` or `[ipv6]:port`) points at loopback on this computer. */
export function isLoopbackEndpoint(endpoint: string): boolean {
  const idx = endpoint.lastIndexOf(':')
  const rawHost = (idx >= 0 ? endpoint.slice(0, idx) : endpoint).trim()
  const unwrapped = rawHost.startsWith('[') && rawHost.endsWith(']') ? rawHost.slice(1, -1) : rawHost
  const host = unwrapped.toLowerCase().replace(/\.$/, '')
  return host === 'localhost' || host === '::1' || host === '0:0:0:0:0:0:0:1' || host.startsWith('127.')
}

export type ResolvedProxyLine = {
  kind: ProxyKind
  endpoint: string
  user?: string
  password?: string
}

export type ResolveProxyOptions = {
  profileId?: string
  /** True when picking a first-hop / server-route proxy (avoids probing local hosts via a remote entry hop). */
  forEntryHop?: boolean
  onDetecting?: (detecting: boolean) => void
}

/** Parses `line` and resolves its protocol without silently defaulting to SOCKS5. */
export async function resolveProxyLine(
  line: string,
  protocol: ProxyProtocolChoice,
  opts: ResolveProxyOptions = {},
): Promise<ResolvedProxyLine> {
  const trimmed = line.trim()
  const vpnScheme = vpnClientUriScheme(trimmed)
  if (vpnScheme) {
    throw new Error(t('This looks like a {scheme}:// VPN link. Run your VPN app locally and click "Detect local VPN" to connect through its local port.', { scheme: vpnScheme }))
  }
  const parts = await api.parseProxyLine(trimmed)
  const creds = { user: parts.user ?? undefined, password: parts.password ?? undefined }
  if (parts.kind) {
    return { kind: parts.kind, endpoint: parts.endpoint, ...creds }
  }
  if (protocol !== 'auto') {
    return { kind: protocol, endpoint: parts.endpoint, ...creds }
  }
  const action = t('Choose SOCKS5 or HTTP above to save it anyway.')
  if (opts.forEntryHop && isLoopbackEndpoint(parts.endpoint)) {
    throw new Error(t('Local proxies cannot be auto-detected here. {action}', { action }))
  }
  opts.onDetecting?.(true)
  try {
    const probed = await api.probeProxyProtocol(trimmed, opts.profileId)
    if (probed.result === 'socks5' || probed.result === 'http') {
      return { kind: probed.result, endpoint: parts.endpoint, ...creds }
    }
    if (probed.result === 'entryDown') {
      const reason = (probed.why ? whyWords(probed.why) : '') || t('The entry hop cannot be reached')
      throw new Error(t('{reason}. {action}', { reason, action }))
    }
    const reason = probed.why ? whyWords(probed.why) : ''
    throw new Error(reason
      ? t('Could not detect proxy protocol ({reason}). {action}', { reason, action })
      : t('Could not detect proxy protocol. {action}', { action }))
  } finally {
    opts.onDetecting?.(false)
  }
}
