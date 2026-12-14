/* A proxy's fields as the page holds them while they are typed (`ProxyFields`). */
import type { ExitView, ProxyNames } from '~/shared/api'

export type ProxyForm = { endpoint: string; user: string; password: string; names: ProxyNames }
export type ProxyKind = 'http' | 'socks5'

/** The fields for what is kept: never its password. */
export function proxyFormOf(view: ExitView): ProxyForm {
  return { endpoint: view.endpoint ?? '', user: view.user ?? '', password: '', names: view.names ?? 'proxy' }
}
