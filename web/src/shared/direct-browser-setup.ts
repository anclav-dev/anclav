/* One-click DirectHost VPS browser installer state and hint parser:
   - `startDirectBrowserInstall` / `useDirectBrowserInstall` share in-flight
     install progress per profile across Control Hub, Browser Settings,
     Modules, and BrowserWorkspace so a user can install the browser on a
     Direct VPS with a single click and zero shell commands on screen (falling
     back to Terminal only when `sudo` requires an interactive password).
   - `queueDirectBrowserAutoInstall` / `takeDirectBrowserAutoInstall` let profile
     creation and browser toggle trigger installation automatically as soon as
     the Direct VPS connects.
   - `splitDirectBrowserHint` parses `Run in Terminal:` messages for fallback
     error views (`BrowserFailed`). */
import { useCallback, useEffect, useRef, useSyncExternalStore } from 'react'

import { api } from './api'
import { t } from './i18n'
import { refreshProfiles } from './profiles-store'
import { showToast } from './ui/toast'

const TERMINAL_HINT_MARKER = 'Run in Terminal:'

export type DirectBrowserHint = {
  summary: string
  command: string
}

export function splitDirectBrowserHint(detail: string | null): DirectBrowserHint | null {
  if (!detail) return null
  const idx = detail.indexOf(TERMINAL_HINT_MARKER)
  if (idx === -1) return null
  const summary = detail.slice(0, idx).trim()
  const command = detail.slice(idx + TERMINAL_HINT_MARKER.length).trim()
  if (!command) return null
  return { summary, command }
}

type InstallSlot = {
  installing: boolean
  error: unknown | null
}

const IDLE_SLOT: InstallSlot = { installing: false, error: null }
const slots = new Map<string, InstallSlot>()
const listeners = new Set<() => void>()
const autoInstallPending = new Map<string, boolean>()

function emit() {
  for (const l of listeners) l()
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener)
  return () => { listeners.delete(listener) }
}

function snapshotOf(profileId: string): InstallSlot {
  return slots.get(profileId) ?? IDLE_SLOT
}

/** Queues automatic one-shot background browser installation once this Direct VPS connects. */
export function queueDirectBrowserAutoInstall(profileId: string) {
  autoInstallPending.set(profileId, false)
}

/** Consumes a queued auto-install marker for `profileId`, returning true once. */
export function takeDirectBrowserAutoInstall(profileId: string): boolean {
  if (!autoInstallPending.has(profileId)) return false
  autoInstallPending.delete(profileId)
  return true
}

/** Reconciles queued Direct VPS browser auto-installs against live profile summaries:
 *  triggers install once when a queued Direct VPS becomes running + noLayer, and
 *  prunes already-ready or deleted entries (only after the profile was seen once
 *  in the list, so an older in-flight snapshot never drops a newly created profile). */
export function reconcileDirectBrowserAutoInstalls(
  profiles: ReadonlyArray<{ id: string; runtimeMode?: string; state: string; browserCap: string }>,
  onNeedsSudo: (profileId: string, command: string) => void,
) {
  if (autoInstallPending.size === 0) return
  const liveIds = new Set<string>()
  for (const p of profiles) {
    liveIds.add(p.id)
    if (autoInstallPending.has(p.id)) autoInstallPending.set(p.id, true)
    if (p.runtimeMode === 'direct_host' && p.state === 'running') {
      if (p.browserCap === 'noLayer' && takeDirectBrowserAutoInstall(p.id)) {
        startDirectBrowserInstall(p.id, onNeedsSudo)
      } else if (p.browserCap !== 'noLayer') {
        autoInstallPending.delete(p.id)
      }
    }
  }
  for (const [id, seen] of autoInstallPending) {
    if (seen && !liveIds.has(id)) autoInstallPending.delete(id)
  }
}

/** Starts background browser installation for a DirectHost VPS profile,
 *  deduplicating concurrent triggers for the same profile. */
export function startDirectBrowserInstall(
  profileId: string,
  onNeedsSudo: (profileId: string, command: string) => void,
  onInstalled?: (profileId: string) => void,
) {
  if (snapshotOf(profileId).installing) return
  autoInstallPending.delete(profileId)
  slots.set(profileId, { installing: true, error: null })
  emit()
  api.browserInstallVps(profileId).then(
    result => {
      slots.set(profileId, IDLE_SLOT)
      emit()
      if (result.status === 'needsSudo') {
        showToast(t('Enter your sudo password in Terminal to finish installing the browser.'), 'info')
        onNeedsSudo(profileId, result.command)
        return
      }
      refreshProfiles()
      onInstalled?.(profileId)
    },
    err => {
      slots.set(profileId, { installing: false, error: err })
      emit()
    },
  )
}

/** Runs one-click background installation of browser dependencies + Camoufox on
 *  a DirectHost VPS, sharing progress across views for the same `profileId`. */
export function useDirectBrowserInstall(
  profileId: string,
  onNeedsSudo: (profileId: string, command: string) => void,
  onInstalled?: (profileId: string) => void,
) {
  const slot = useSyncExternalStore(subscribe, () => snapshotOf(profileId), () => IDLE_SLOT)
  const onNeedsSudoRef = useRef(onNeedsSudo)
  const onInstalledRef = useRef(onInstalled)
  useEffect(() => {
    onNeedsSudoRef.current = onNeedsSudo
    onInstalledRef.current = onInstalled
  })

  const install = useCallback(() => {
    startDirectBrowserInstall(
      profileId,
      (id, cmd) => onNeedsSudoRef.current(id, cmd),
      id => onInstalledRef.current?.(id),
    )
  }, [profileId])

  return {
    installing: slot.installing,
    error: slot.error,
    install,
  }
}
