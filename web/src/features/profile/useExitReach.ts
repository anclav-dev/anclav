/* Whether the profile's exit lets its agents through: the last check the core
   keeps in memory, then each one it runs (after a save, a start, an install)
   as it comes; `again` asks for a new one. `undefined` while the first answer
   comes, `null` before any check. Never on a timer. */
import { useEffect, useState } from 'react'

import { api, type ExitReach } from '~/shared/api'
import { showError } from '~/shared/ui/error-toast'

const CHECKING: ExitReach = { state: 'checking' }

export function useExitReach(id: string) {
  const [shown, setShown] = useState<{ id: string; reach: ExitReach | null } | null>(null)
  useEffect(() => {
    let live = true
    api.exitReach(id, false).then(
      reach => { if (live) setShown(s => (s?.id === id ? s : { id, reach })) },
      () => { if (live) setShown({ id, reach: null }) },
    )
    const stop = api.onExitReach(change => { if (change.id === id) setShown({ id, reach: change.reach }) })
    return () => {
      live = false
      stop()
    }
  }, [id])
  const again = () => {
    setShown({ id, reach: CHECKING })
    api.exitReach(id, true).then(
      reach => setShown({ id, reach }),
      (e: unknown) => {
        setShown({ id, reach: null })
        showError(e)
      },
    )
  }
  return { reach: shown?.id === id ? shown.reach : undefined, again }
}
