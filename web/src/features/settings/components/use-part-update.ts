/* Whether the server part on a server is the one this app carries (ADR 0019).
   The comparison itself is the core's, on every view of the server
   (`partUpdate`: the newer version this app has); what is on the server is
   read by a check, which the person asks for («Check for update») and which
   also runs by itself when a server's fold opens, at most every few hours —
   like the app's own update check. */
import { useEffect, useRef, useState } from 'react'

import { api, type ServerView } from '~/shared/api'
import { showError } from '~/shared/ui/error-toast'

/** A server's part is read again by itself at most this often. */
export const PART_CHECK_EVERY_MS = 4 * 60 * 60 * 1000

/** When each server's part was last read, in this run of the app. */
const lastRead = new Map<string, number>()

function hasPart(server: ServerView): boolean {
  return server.health.state === 'checked' && Boolean(server.health.facts?.part)
}

/** «Check for update»: reads the server again; `latest` once it says there is none. */
export function usePartUpdate(server: ServerView, onChange: (s: ServerView) => void) {
  const [checking, setChecking] = useState(false)
  const [latestFor, setLatestFor] = useState<string | null>(null)
  const check = () => {
    setChecking(true)
    lastRead.set(server.id, Date.now())
    api.checkServer(server.id).then(s => {
      onChange(s)
      setLatestFor(hasPart(s) && !s.partUpdate ? (s.health.facts?.part ?? null) : null)
    }, showError).finally(() => setChecking(false))
  }
  // «The latest» holds for the version it was said of only.
  const latest = latestFor !== null && latestFor === server.health.facts?.part && !server.partUpdate
  return { checking, latest, check }
}

/** Reads the server's part again by itself when its fold opens, at most every
 *  `PART_CHECK_EVERY_MS`; nothing is said when it cannot. */
export function useAutoPartCheck(server: ServerView, open: boolean, onChange: (s: ServerView) => void) {
  const latest = useRef(onChange)
  useEffect(() => { latest.current = onChange })
  const due = open && hasPart(server)
  const id = server.id
  useEffect(() => {
    if (!due) return
    const now = Date.now()
    if (now - (lastRead.get(id) ?? 0) < PART_CHECK_EVERY_MS) return
    lastRead.set(id, now)
    api.checkServer(id).then(s => latest.current(s), () => {})
  }, [due, id])
}

/** Forgets when servers were read (tests). */
export function forgetPartChecks() {
  lastRead.clear()
}
