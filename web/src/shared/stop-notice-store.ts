/* Persisted dismissals for automatic machine-stop notices (idle or low battery):
   a notice stays visible across page switches and app reloads until the user
   closes it with `✕`. Once the machine starts or runs again, its dismissal is
   automatically cleared so a future automatic stop shows a fresh notice. */
import { useSyncExternalStore } from 'react'

import type { ProfileSummary } from './api-types'
import { readStored, STORAGE_KEYS, writeStoredJson } from './storage'

const listeners = new Set<() => void>()
let loaded = false
let dismissed = new Set<string>()

function ensureLoaded(): Set<string> {
  if (loaded) return dismissed
  loaded = true
  const raw = readStored(STORAGE_KEYS.dismissedStopNotices)
  if (!raw) return dismissed
  try {
    const parsed: unknown = JSON.parse(raw)
    if (Array.isArray(parsed)) {
      dismissed = new Set(parsed.filter((v): v is string => typeof v === 'string' && v.length > 0))
    }
  } catch {
    dismissed = new Set()
  }
  return dismissed
}

function saveAndNotify(): void {
  writeStoredJson(STORAGE_KEYS.dismissedStopNotices, [...dismissed])
  for (const listener of listeners) listener()
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener)
  return () => { listeners.delete(listener) }
}

/** Whether the user has dismissed the current auto-stop notice for `profileId`. */
export function isStopNoticeDismissed(profileId: string): boolean {
  return ensureLoaded().has(profileId)
}

/** Persistently hides the current auto-stop notice for `profileId` until it runs again. */
export function dismissStopNotice(profileId: string): void {
  const set = ensureLoaded()
  if (set.has(profileId)) return
  set.add(profileId)
  saveAndNotify()
}

/** Clears a single profile's dismissal (e.g. on start or profile deletion). */
export function clearStopNoticeDismissal(profileId: string): void {
  const set = ensureLoaded()
  if (!set.delete(profileId)) return
  saveAndNotify()
}

/** Clears dismissals for any profile currently starting or running so a future
 *  automatic stop always shows a fresh notice. */
export function clearStopNoticesForActive(
  profiles: readonly Pick<ProfileSummary, 'id' | 'state'>[],
): void {
  const set = ensureLoaded()
  if (set.size === 0) return
  let changed = false
  for (const p of profiles) {
    if ((p.state === 'running' || p.state === 'starting') && set.delete(p.id)) {
      changed = true
    }
  }
  if (changed) saveAndNotify()
}

/** Subscribes to whether `profileId`'s current auto-stop notice is dismissed. */
export function useStopNoticeDismissed(profileId: string): boolean {
  return useSyncExternalStore(
    subscribe,
    () => ensureLoaded().has(profileId),
    () => false,
  )
}

/** Resets cached in-memory state so tests reload cleanly from storage. */
export function resetStopNoticesForTests(): void {
  loaded = false
  dismissed = new Set()
  for (const listener of listeners) listener()
}
