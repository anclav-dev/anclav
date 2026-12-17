/* The servers another one may go through (ADR 0019); the proxy list comes
   from `shared/proxy-library.ts`. */
import { useEffect, useState } from 'react'

import { api, type ServerView } from '~/shared/api'

/** The servers another one may go through while `active`: kept, not `self`,
 *  and not reached through a server themselves (one step only). */
export function useViaServers(active: boolean, self: string | null) {
  const [servers, setServers] = useState<ServerView[] | null>(null)
  useEffect(() => {
    if (!active) return
    let current = true
    api.listServers().then(found => { if (current) setServers(found) }, () => { if (current) setServers([]) })
    return () => { current = false }
  }, [active])
  return servers?.filter(s => s.id !== self && !s.via) ?? null
}
