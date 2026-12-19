/* Whether the server part on a server is the one this app carries (ADR 0019).
   The comparison itself is the core's, on every view of the server
   (`partUpdate`: the newer version this app has); what is on the server is
   read by a check, which the person asks for («Check for update») and which
   also runs by itself when a server's fold opens, at most every few hours —
   like the app's own update check. */
import { useCallback, useEffect, useRef, useState } from 'react'

import { api, type ServerView } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { showError } from '~/shared/ui/error-toast'
import { showToast } from '~/shared/ui/toast'

/** A server's part is read again by itself at most this often. */
export const PART_CHECK_EVERY_MS = 4 * 60 * 60 * 1000

/** When each server's part was last read, in this run of the app. */
const lastRead = new Map<string, number>()

function hasPart(server: ServerView): boolean {
  return server.health.state === 'checked' && Boolean(server.health.facts?.part)
}

/** Checks every configured server for server-part updates and reports a summary toast. */
export function useCheckAllServers(
  list: ServerView[] | null,
  onBatch: (updatedById: Map<string, ServerView>) => void,
) {
  const [checkingAll, setCheckingAll] = useState(false)
  const checkingRef = useRef(false)
  const mountedRef = useRef(true)
  useEffect(() => {
    mountedRef.current = true
    return () => { mountedRef.current = false }
  }, [])

  const checkAll = useCallback(async () => {
    if (!list || list.length === 0 || checkingRef.current) return
    checkingRef.current = true
    setCheckingAll(true)
    try {
      const results = await Promise.allSettled(list.map(s => api.checkServer(s.id)))
      const updatedById = new Map<string, ServerView>()
      const now = Date.now()
      let failed = 0
      for (const r of results) {
        if (r.status === 'fulfilled') {
          updatedById.set(r.value.id, r.value)
          if (r.value.health.state === 'checked') lastRead.set(r.value.id, now)
          else failed += 1
        } else {
          failed += 1
        }
      }
      if (!mountedRef.current) return
      if (updatedById.size > 0) onBatch(updatedById)
      const updates = [...updatedById.values()].filter(s => s.health.state === 'checked' && Boolean(s.partUpdate)).length
      if (updates > 0) {
        showToast(tn(updates, { one: '{n} server update available.', other: '{n} server updates available.' }), 'info')
      } else if (failed === list.length) {
        showToast(t('Could not reach any server to check for updates.'), 'error')
      } else if (failed > 0) {
        showToast(t('Checked reachable servers: all up to date ({n} unreachable).', { n: failed }), 'info')
      } else {
        showToast(t('All servers are up to date.'), 'success')
      }
    } finally {
      checkingRef.current = false
      if (mountedRef.current) setCheckingAll(false)
    }
  }, [list, onBatch])
  return { checkingAll, checkAll }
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
