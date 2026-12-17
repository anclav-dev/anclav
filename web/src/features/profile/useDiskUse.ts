/* What a profile's disk really takes on this computer, read from the host when
   the card is shown and again when the machine starts or stops (it changes
   while it runs, but an idle page renders nothing until something changes).
   `null` until it is known, or before the disk was made. */
import { useEffect, useState } from 'react'

import { api } from '~/shared/api'

export function useDiskUse(id: string, running: boolean, enabled = true): number | null {
  const [found, setFound] = useState<{ id: string; bytes: number | null } | null>(null)
  useEffect(() => {
    if (!enabled) return
    let live = true
    api.diskUse(id).then(
      bytes => { if (live) setFound({ id, bytes }) },
      () => { /* the next start or stop asks again */ },
    )
    return () => { live = false }
  }, [id, running, enabled])
  return enabled && found?.id === id ? found.bytes : null
}
