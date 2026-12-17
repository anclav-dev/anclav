/* A server's route in words: the choices and the hint under them. */
import type { ServerView } from '~/shared/api'
import { t } from '~/shared/i18n'
import type { SelectOption } from '~/shared/ui/option-select'

/** `none`: a kept route that reaches nothing (never offered, only shown). */
export type RouteKind = 'system' | 'tor' | 'proxy' | 'wireguard' | 'server' | 'none'

export const ROUTE_KINDS: SelectOption<RouteKind>[] = [
  { value: 'system', label: t('Directly') },
  { value: 'tor', label: t('Through Tor') },
  { value: 'proxy', label: t('Through a proxy') },
  { value: 'wireguard', label: t('Through a WireGuard tunnel') },
  { value: 'server', label: t('Through another server (SSH)') },
]

/** How the server is reached now, as one of the choices. */
export function routeKindOf(server: Pick<ServerView, 'route' | 'via'>): RouteKind {
  if (server.via) return 'server'
  switch (server.route.kind) {
    case 'tor': return 'tor'
    case 'http': case 'socks5': return 'proxy'
    case 'wireguard': return 'wireguard'
    case 'none': return 'none'
    default: return 'system'
  }
}

/** The choices, with the kept one first when it reaches nothing. */
export function routeKindOptions(current: RouteKind): SelectOption<RouteKind>[] {
  return current === 'none'
    ? [{ value: 'none', label: t('Not set: reaches nothing'), disabled: true }, ...ROUTE_KINDS]
    : ROUTE_KINDS
}

export function routeHint(kind: RouteKind): string {
  switch (kind) {
    case 'system': return t('The server sees this computer’s address.')
    case 'tor': return t('The app’s own Tor client: the server sees a Tor exit’s address. The first connection can take a minute.')
    case 'proxy': return t('The server sees the proxy’s address, not this computer’s. Proxies come from your proxy list.')
    case 'wireguard': return t('The server sees the WireGuard peer’s address, not this computer’s.')
    case 'server': return t('The app connects to your other server first and goes on from there: this server sees that server’s address.')
    case 'none': return t('No way to reach this server is set, so the app reaches nothing there: pick one.')
  }
}
