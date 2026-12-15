/* Whether the profile's exit lets its agents through: the last check the core
   keeps in memory, then each one it runs (after a save, a start, an install)
   as it comes; `again` asks for a new one. `undefined` while the first answer
   comes, `null` before any check. Never on a timer. */
import { useEffect, useRef, useState } from 'react'

import { api, type ExitReach } from '~/shared/api'
import { showError } from '~/shared/ui/error-toast'

const CHECKING: ExitReach = { state: 'checking' }

export function useExitReach(id: string) {
  const [shown, setShown] = useState<{ id: string; reach: ExitReach | null } | null>(null)
  const genRef = useRef(0)
  useEffect(() => {
    let live = true
    const gen = ++genRef.current
    api.exitReach(id, false).then(
      reach => { if (live && genRef.current === gen) setShown(s => (s?.id === id ? s : { id, reach })) },
      () => { if (live && genRef.current === gen) setShown({ id, reach: null }) },
    )
    const stop = api.onExitReach(change => { if (live && change.id === id) setShown({ id, reach: change.reach }) })
    return () => {
      live = false
      genRef.current += 1
      stop()
    }
  }, [id])
  const again = () => {
    const gen = ++genRef.current
    setShown({ id, reach: CHECKING })
    api.exitReach(id, true).then(
      reach => { if (genRef.current === gen) setShown({ id, reach }) },
      (e: unknown) => {
        if (genRef.current !== gen) return
        setShown({ id, reach: null })
        showError(e)
      },
    )
  }
  return { reach: shown?.id === id ? shown.reach : undefined, again }
}
