/* Where the running machines' exits are, as each found out when it started:
   asked once per machine while the Overview shows it, again after the machine
   stopped and started. A missing id: not asked or still coming; `null`: the
   machine has no answer. */
import { useEffect, useState } from 'react'

import { api, type ExitAddress } from '~/shared/api'

export type ExitAddresses = Record<string, ExitAddress | null>

export function useExitAddresses(running: string[]): ExitAddresses {
  const [found, setFound] = useState<ExitAddresses>({})
  const key = running.join('\n')
  useEffect(() => {
    let live = true
    for (const id of key ? key.split('\n') : []) {
      api.exitAddress(id, false).then(
        address => { if (live) setFound(f => ({ ...f, [id]: address })) },
        () => { if (live) setFound(f => ({ ...f, [id]: null })) },
      )
    }
    return () => { live = false }
  }, [key])
  // A machine that stopped is not shown where it was; its next start asks again.
  return Object.fromEntries(running.filter(id => id in found).map(id => [id, found[id]]))
}
