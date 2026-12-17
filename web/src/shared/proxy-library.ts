/* The person's proxy list as every proxy picker reads it (`proxy-pick.tsx`):
   loaded while a picker is shown, with a just-added proxy put in, and which
   list entry a kept route (copied from the list) came from. */
import { useEffect, useState } from 'react'

import { api, type ExitView, type SavedProxyView } from './api'

/** The proxy list while `active`; `add` puts a new one in, `refresh` reads it again. */
export function useProxyLibrary(active: boolean) {
  const [proxies, setProxies] = useState<SavedProxyView[] | null>(null)
  const [round, setRound] = useState(0)
  useEffect(() => {
    if (!active) return
    let current = true
    api.listProxies().then(found => { if (current) setProxies(found) }, () => { if (current) setProxies([]) })
    return () => { current = false }
  }, [active, round])
  const add = (p: SavedProxyView) => setProxies(list => [...(list ?? []).filter(x => x.id !== p.id), p])
  const refresh = () => setRound(n => n + 1)
  return { proxies, add, refresh }
}

/** The list entry a route (a server's, an exit, an entry hop) copied from the
 *  list came from, when one matches it. */
export function libraryProxyOf(
  route: Pick<ExitView, 'endpoint' | 'user'> & { kind: string },
  proxies: readonly SavedProxyView[],
): string | null {
  if (route.kind !== 'http' && route.kind !== 'socks5') return null
  const found = proxies.find(p => p.kind === route.kind && p.endpoint === route.endpoint
    && (p.user ?? '') === (route.user ?? ''))
  return found?.id ?? null
}
