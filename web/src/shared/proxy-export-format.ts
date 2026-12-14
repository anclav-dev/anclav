/* Shared format metadata and masked preview renderer for Proxy Library export.
   Real credentials never enter the WebView: Rust (`proxy_export.rs`) reads the
   password from `vault.enc` and writes straight to the OS clipboard. */
import type { ProxyExportFormat, SavedProxyView } from './api-types-proxies'

export type ProxyExportOption = {
  id: ProxyExportFormat
  label: string
  /** Optional short pattern shown on the right when `label` isn't already the pattern. */
  pattern?: string
  mono?: boolean
}

export const PROXY_EXPORT_OPTIONS: readonly ProxyExportOption[] = [
  { id: 'url', label: 'URL', pattern: 'scheme://user:pass@host:port' },
  { id: 'hostPortUserPass', label: 'host:port:user:pass', mono: true },
  { id: 'userPassAtHostPort', label: 'user:pass@host:port', mono: true },
  { id: 'hostPortAtUserPass', label: 'host:port@user:pass', mono: true },
  { id: 'curl', label: 'curl', pattern: "curl --proxy '…'" },
  { id: 'json', label: 'JSON', pattern: '{ "type", "host", "port", … }' },
] as const

export const DEFAULT_PROXY_EXPORT_FORMAT: ProxyExportFormat = 'url'

const VALID_FORMATS = new Set<string>(PROXY_EXPORT_OPTIONS.map(o => o.id))

export function isProxyExportFormat(value: unknown): value is ProxyExportFormat {
  return typeof value === 'string' && VALID_FORMATS.has(value)
}

function splitEndpoint(endpoint: string): { host: string; port: number; formatted: string } {
  const trimmed = endpoint.trim()
  if (trimmed.startsWith('[')) {
    const close = trimmed.indexOf(']')
    if (close > 0) {
      const host = trimmed.slice(1, close)
      const port = Number(trimmed.slice(close + 2)) || 0
      return { host, port, formatted: trimmed }
    }
  }
  const colon = trimmed.lastIndexOf(':')
  if (colon > 0 && trimmed.indexOf(':') === colon) {
    const host = trimmed.slice(0, colon)
    const port = Number(trimmed.slice(colon + 1)) || 0
    return { host, port, formatted: trimmed }
  }
  return { host: trimmed, port: 0, formatted: trimmed }
}

/** Renders a masked preview (or preview-mode clipboard string) matching Rust's
 *  `proxy_export::format_proxy`. */
export function formatProxyPreview(
  proxy: SavedProxyView,
  format: ProxyExportFormat,
  passwordMask = '••••••••',
): string {
  const { host, port, formatted } = splitEndpoint(proxy.endpoint)
  const scheme = proxy.kind === 'socks5' ? 'socks5' : 'http'
  const user = proxy.user?.trim() || ''
  const hasAuth = Boolean(user)
  const pass = proxy.hasPassword ? passwordMask : ''

  switch (format) {
    case 'url':
      return hasAuth ? `${scheme}://${user}:${pass}@${formatted}` : `${scheme}://${formatted}`
    case 'hostPortUserPass':
      return hasAuth ? `${formatted}:${user}:${pass}` : formatted
    case 'userPassAtHostPort':
      return hasAuth ? `${user}:${pass}@${formatted}` : formatted
    case 'hostPortAtUserPass':
      return hasAuth ? `${formatted}@${user}:${pass}` : formatted
    case 'curl': {
      const curlScheme = proxy.kind === 'socks5' ? 'socks5h' : 'http'
      const url = hasAuth ? `${curlScheme}://${user}:${pass}@${formatted}` : `${curlScheme}://${formatted}`
      return `curl --proxy '${url}' https://api.ipify.org`
    }
    case 'json': {
      const payload: Record<string, string | number> = {}
      if (proxy.name) payload.name = proxy.name
      payload.type = scheme
      payload.host = host
      payload.port = port
      if (hasAuth) {
        payload.username = user
        payload.password = pass
      }
      return JSON.stringify(payload, null, 2)
    }
  }
}
