/* «Providers» as it is after the core updated the profile's harnesses on their
   own as its machine started (ADR 0011): the new versions, or why one failed. */
import { useEffect, useRef } from 'react'

import { api, type HarnessesView } from '~/shared/api'

export function useAutoUpdates(profileId: string, onView: (view: HarnessesView) => void) {
  const latest = useRef(onView)
  useEffect(() => { latest.current = onView })
  useEffect(() => api.onHarnesses(change => {
    if (change.id === profileId) latest.current(change.view)
  }), [profileId])
}
