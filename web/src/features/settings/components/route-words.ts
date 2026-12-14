/* A server's route in words: the choices and the hint under them. */
import { t } from '~/shared/i18n'
import type { SelectOption } from '~/shared/ui/option-select'

export type RouteKind = 'system' | 'socks5' | 'http' | 'wireguard'

export const ROUTE_KINDS: SelectOption<RouteKind>[] = [
  { value: 'system', label: t('Directly') },
  { value: 'socks5', label: t('Through a SOCKS5 proxy or Tor') },
  { value: 'http', label: t('Through an HTTP proxy') },
  { value: 'wireguard', label: t('Through a WireGuard tunnel') },
]

export function routeHint(kind: RouteKind): string {
  if (kind === 'system') return t('The server sees this computer’s address.')
  if (kind === 'wireguard') return t('The server sees the WireGuard peer’s address, not this computer’s.')
  const hint = t('The server will see the proxy’s or VPN’s address, not this computer’s.')
  return kind === 'socks5' ? `${hint} ${t('Tor: 127.0.0.1:9150 (Tor Browser) or 127.0.0.1:9050.')}` : hint
}
