/* Cross-feature coordinator for long-running machine work (harness installs,
   updates, removals) so:
   - `ProfileHeader` / `useEndingGuard` can warn before stopping or restarting
     while an install runs (including background post-create installs);
   - `ProvidersSection` can show the active background install as busy and
     block duplicate concurrent installs;
   - `OverviewSection` and `ProvidersSection` stay live when a background
     install finishes without waiting for a manual reload. */
import { useSyncExternalStore } from 'react'

import type { HarnessesView } from './api-types-harnesses'

const working = new Map<string, number>()
const pendingHarness = new Map<string, string>()
const pendingListeners = new Set<() => void>()
const viewListeners = new Map<string, Set<(view: HarnessesView) => void>>()

function notifyPending() {
  for (const listener of pendingListeners) listener()
}

/** Marks `profileId`'s machine as performing long work until the returned
 *  cleanup function is called. */
export function beginWork(profileId: string): () => void {
  working.set(profileId, (working.get(profileId) ?? 0) + 1)
  let ended = false
  return () => {
    if (ended) return
    ended = true
    const left = (working.get(profileId) ?? 1) - 1
    if (left > 0) working.set(profileId, left)
    else working.delete(profileId)
  }
}

export function machineWorks(profileId: string): boolean {
  return working.has(profileId)
}

/** Tracks the harness currently installing in the background for `profileId`. */
export function setHarnessPending(profileId: string, harnessId: string | null): void {
  const prev = pendingHarness.get(profileId) ?? null
  if (prev === harnessId) return
  if (harnessId === null) pendingHarness.delete(profileId)
  else pendingHarness.set(profileId, harnessId)
  notifyPending()
}

export function pendingHarnessFor(profileId: string): string | null {
  return pendingHarness.get(profileId) ?? null
}

/** Reactively reads the currently installing background harness for `profileId`. */
export function usePendingHarness(profileId: string): string | null {
  return useSyncExternalStore(
    listener => {
      pendingListeners.add(listener)
      return () => { pendingListeners.delete(listener) }
    },
    () => pendingHarness.get(profileId) ?? null,
    () => null,
  )
}

/** Broadcasts an updated `HarnessesView` to mounted profile views (`Overview`, `Providers`). */
export function publishHarnessesView(profileId: string, view: HarnessesView): void {
  const subs = viewListeners.get(profileId)
  if (!subs) return
  for (const cb of [...subs]) cb(view)
}

/** Subscribes to live `HarnessesView` updates published for `profileId`. */
export function subscribeHarnesses(
  profileId: string,
  listener: (view: HarnessesView) => void,
): () => void {
  let subs = viewListeners.get(profileId)
  if (!subs) {
    subs = new Set()
    viewListeners.set(profileId, subs)
  }
  subs.add(listener)
  return () => {
    subs.delete(listener)
    if (subs.size === 0) viewListeners.delete(profileId)
  }
}
