/* The profile list, one for the whole window: the sidebar, the overview and a
   profile's page read the same states. It loads once, then follows the core's
   `profiles` events (the app's own starts and stops, and machines started or
   stopped from the command line). A start or stop that failed later is told
   with a toast; one that needs a guest image offers the import. */
import { useCallback, useSyncExternalStore } from 'react'

import { api, CoreError, errorMessage, type MachineError, type ProfileState, type ProfileSummary } from './api'
import { t } from './i18n'
import { showFailure } from './failure-toast'
import { clearStopNoticesForActive } from './stop-notice-store'
import { showError } from './ui/error-toast'
import { onWinEngineBecameRunnable } from './win-engine-store'

export type ProfilesState =
  | { status: 'loading' }
  | { status: 'ready'; profiles: ProfileSummary[] }
  | { status: 'error'; message: string }

let state: ProfilesState = { status: 'loading' }
let byId = new Map<string, ProfileSummary>()
const subscribers = new Set<() => void>()
let following = false
let loadSeq = 0

/** Deep structural equality for plain JSON profile summary values so unchanged
 *  profiles keep their object reference across `PROFILES_EVENT` refreshes. */
function sameValue(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true
  if (typeof a !== 'object' || typeof b !== 'object' || a === null || b === null) return false
  if (Array.isArray(a) || Array.isArray(b)) {
    return Array.isArray(a) && Array.isArray(b) && a.length === b.length && a.every((v, i) => sameValue(v, b[i]))
  }
  const aObj = a as Record<string, unknown>
  const bObj = b as Record<string, unknown>
  const aKeys = Object.keys(aObj)
  const bKeys = Object.keys(bObj)
  if (aKeys.length !== bKeys.length) return false
  return aKeys.every(k => Object.hasOwn(bObj, k) && sameValue(aObj[k], bObj[k]))
}

function set(next: ProfilesState) {
  if (next.status === 'ready') {
    clearStopNoticesForActive(next.profiles)
    const nextById = new Map<string, ProfileSummary>()
    const nextProfiles = next.profiles.map(p => {
      const prev = byId.get(p.id)
      const kept = prev && sameValue(prev, p) ? prev : p
      nextById.set(p.id, kept)
      return kept
    })
    if (
      state.status === 'ready'
      && state.profiles.length === nextProfiles.length
      && state.profiles.every((p, i) => p === nextProfiles[i])
    ) return
    byId = nextById
    state = { status: 'ready', profiles: nextProfiles }
  } else {
    byId = new Map()
    state = next
  }
  for (const s of subscribers) s()
}

function load() {
  const seq = ++loadSeq
  api.listProfiles().then(
    profiles => { if (seq === loadSeq) set({ status: 'ready', profiles }) },
    (error: unknown) => { if (seq === loadSeq) set({ status: 'error', message: errorMessage(error) }) },
  )
}

function nameOf(id: string): string {
  return byId.get(id)?.name ?? id
}

function tellFailure(e: MachineError) {
  const error = new CoreError(e)
  // Only a start reads the secrets: one their store refused starts again.
  const retry = e.code.startsWith('store') ? () => { void api.startMachine(e.id).catch(showError) } : undefined
  showFailure(t('{name}: {message}', { name: nameOf(e.id), message: error.message }), error, retry)
}

function follow() {
  if (following) return
  following = true
  api.onProfiles(profiles => {
    loadSeq += 1
    set({ status: 'ready', profiles })
  })
  api.onMachineError(tellFailure)
  onWinEngineBecameRunnable(() => {
    if (state.status === 'error') set({ status: 'loading' })
    load()
  })
  load()
}

function subscribe(onChange: () => void) {
  follow()
  subscribers.add(onChange)
  return () => { subscribers.delete(onChange) }
}

/** The profile list from the core, with a way to ask again after a failure. */
export function useProfiles(): { state: ProfilesState; reload: () => void } {
  const current = useSyncExternalStore(subscribe, () => state)
  const reload = useCallback(() => {
    set({ status: 'loading' })
    load()
  }, [])
  return { state: current, reload }
}

/** One profile as the list knows it right now; `undefined` before it loads. */
export function profileSummary(id: string): ProfileSummary | undefined {
  return byId.get(id)
}

/** One profile as the list knows it; `undefined` before it loads. Re-renders
 *  only when this profile's summary actually changes. */
export function useProfileSummary(id: string): ProfileSummary | undefined {
  return useSyncExternalStore(subscribe, () => byId.get(id))
}

/** One profile's machine state as the list knows it; `undefined` before it
 *  loads. Re-renders only when this profile's state changes. */
export function useProfileState(id: string): ProfileState | undefined {
  return useSyncExternalStore(subscribe, () => byId.get(id)?.state)
}

/** The id of the `n`-th profile in the list (from 1), as the sidebar shows it. */
export function profileAt(n: number): string | undefined {
  return state.status === 'ready' ? state.profiles[n - 1]?.id : undefined
}

/** After the page changed the list itself (a new or deleted profile): ask again
 *  without showing the loading state. */
export function refreshProfiles() {
  load()
}
