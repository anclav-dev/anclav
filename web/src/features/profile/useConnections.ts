/* Live connection log hook shared by the inline «Connection log» card and its
   full-workspace filtered view: reads `listConnections` on mount and re-reads
   when the core emits `onConnections`, coalescing overlapping refreshes without
   polling on a timer. */
import { useEffect, useRef, useState } from 'react'

import { api, errorMessage, type ConnectionRow } from '~/shared/api'

/** Entries asked of the core per batch. */
export const CONNECTIONS_BATCH = 200

type ReadState =
  | { key: string; rows: ConnectionRow[] }
  | { key: string; error: string }

export function useConnections(profileId: string, initialLimit = CONNECTIONS_BATCH) {
  const [prevProfileId, setPrevProfileId] = useState(profileId)
  const [limit, setLimit] = useState(initialLimit)
  const [read, setRead] = useState<ReadState | null>(null)

  if (prevProfileId !== profileId) {
    setPrevProfileId(profileId)
    setLimit(initialLimit)
  }

  const key = `${profileId}:${limit}`
  const asked = useRef({ key, limit })
  useEffect(() => {
    asked.current = { key, limit }
  })

  useEffect(() => {
    let live = true
    let reading = false
    let again = false
    const once = () => {
      if (reading) {
        again = true
        return
      }
      reading = true
      const ask = asked.current
      api.listConnections(profileId, ask.limit, false)
        .then(
          rows => { if (live) setRead({ key: ask.key, rows }) },
          (e: unknown) => { if (live) setRead({ key: ask.key, error: errorMessage(e) }) },
        )
        .finally(() => {
          reading = false
          if (again && live) {
            again = false
            once()
          }
        })
    }
    once()
    const stop = api.onConnections(id => { if (id === profileId) once() })
    return () => {
      live = false
      stop()
    }
  }, [profileId, key])

  // Keep rows from an earlier batch for the same profile while loading a larger batch.
  const sameProfile = read !== null && 'rows' in read && read.key.startsWith(`${profileId}:`)
  const shown = read?.key === key || sameProfile ? read : null
  const rows = shown && 'rows' in shown ? shown.rows : null
  const error = shown && 'error' in shown ? shown.error : null
  const more = rows !== null && rows.length >= limit

  return {
    rows,
    error,
    more,
    loadMore: () => setLimit(current => current + CONNECTIONS_BATCH),
  }
}
