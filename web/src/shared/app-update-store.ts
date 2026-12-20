/* Reactive store for desktop app update checks, in-app downloads, and 1-click
   installs. Shared by both the sidebar update control and Settings → About so
   progress and state stay synchronized everywhere in the app. */
import { useSyncExternalStore } from 'react'

import { api, CoreError, type AppUpdateCheck, type AppUpdateProgress } from './api'
import { STORAGE_KEYS, readStored, removeStored, writeStored } from './storage'
import { onWinEngineBecameRunnable } from './win-engine-store'

const INITIAL_DELAY_MS = 500
const POLL_INTERVAL_MS = 4 * 60 * 60 * 1000
const FOCUS_MIN_INTERVAL_MS = 60 * 60 * 1000

export type AppUpdateState = {
  check: AppUpdateCheck | null
  progress: AppUpdateProgress
  checking: boolean
  installing: boolean
  error: unknown
  dismissedVersion: string | null
  autoUpdate: boolean
}

const listeners = new Set<() => void>()

function readAutoUpdate(): boolean {
  return readStored(STORAGE_KEYS.autoUpdate) !== '0'
}

function initialState(): AppUpdateState {
  return {
    check: null,
    progress: { state: 'idle' },
    checking: false,
    installing: false,
    error: null,
    dismissedVersion: readStored(STORAGE_KEYS.dismissedUpdateVersion),
    autoUpdate: readAutoUpdate(),
  }
}

let state: AppUpdateState = initialState()
let monitorStarted = false
let runnableRetryPending = false
let lastCheckAtMs = 0
let stopEvent: (() => void) | null = null
let stopWinEngine: (() => void) | null = null
let stopFocus: (() => void) | null = null
let startTimer: ReturnType<typeof setTimeout> | null = null
let pollTimer: ReturnType<typeof setInterval> | null = null
let envSuppressedCache: boolean | null = null
let envSuppressedPending: Promise<boolean> | null = null
let envSuppressedGen = 0

async function isSilentCheckSuppressed(): Promise<boolean> {
  if (envSuppressedCache !== null) return envSuppressedCache
  if (!envSuppressedPending) {
    const gen = envSuppressedGen
    envSuppressedPending = Promise.resolve().then(() => api.telemetryState()).then(
      v => {
        const suppressed = Boolean(v.envDisabled)
        if (gen === envSuppressedGen) envSuppressedCache = suppressed
        return suppressed
      },
      () => false,
    ).finally(() => {
      if (gen === envSuppressedGen) envSuppressedPending = null
    })
  }
  return envSuppressedPending
}

function emit(next: AppUpdateState) {
  state = next
  for (const listener of listeners) listener()
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener)
  return () => { listeners.delete(listener) }
}

function getSnapshot(): AppUpdateState {
  return state
}

function isRealDesktop(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window
}

function isPreviewUpdateDemo(): boolean {
  return typeof window !== 'undefined' && new URLSearchParams(window.location.search).get('preview-update') === '1'
}

function stopSchedule(): void {
  stopFocus?.()
  stopFocus = null
  if (startTimer !== null) { clearTimeout(startTimer); startTimer = null }
  if (pollTimer !== null) { clearInterval(pollTimer); pollTimer = null }
}

function startSchedule(immediateDelayMs: number): void {
  stopSchedule()
  if (!state.autoUpdate || !isRealDesktop() || envSuppressedCache === true) return
  const gen = envSuppressedGen
  void isSilentCheckSuppressed().then(suppressed => {
    if (suppressed && gen === envSuppressedGen) stopSchedule()
  })
  startTimer = setTimeout(() => { void checkAppUpdate({ silent: true, background: true }) }, immediateDelayMs)
  pollTimer = setInterval(() => { void checkAppUpdate({ silent: true, background: true }) }, POLL_INTERVAL_MS)
  const onWake = () => {
    if (!state.autoUpdate) return
    if (typeof document !== 'undefined' && document.visibilityState === 'hidden') return
    if (Date.now() - lastCheckAtMs >= FOCUS_MIN_INTERVAL_MS) {
      void checkAppUpdate({ silent: true, background: true })
    }
  }
  window.addEventListener('focus', onWake)
  document.addEventListener('visibilitychange', onWake)
  stopFocus = () => {
    window.removeEventListener('focus', onWake)
    document.removeEventListener('visibilitychange', onWake)
  }
}

/** Human-readable localized message for a failed `AppUpdateProgress`. */
export function appUpdateProgressError(progress: AppUpdateProgress): unknown {
  return progress.state === 'failed' ? new CoreError(progress.error) : null
}

/** Toggles automatic background update checks and silent staged downloads. */
export function setAutoUpdate(enabled: boolean): void {
  writeStored(STORAGE_KEYS.autoUpdate, enabled ? '1' : '0')
  emit({ ...state, autoUpdate: enabled })
  if (!monitorStarted) return
  if (enabled) {
    startSchedule(0)
  } else {
    stopSchedule()
  }
}

/** Checks GitHub Releases (signed `app-update.json` when available) for a newer
 *  desktop version. Silent background checks never overwrite existing state on
 *  offline or rate-limit errors. */
export async function checkAppUpdate(options?: {
  silent?: boolean
  background?: boolean
  checkFn?: () => Promise<AppUpdateCheck>
}): Promise<AppUpdateCheck | null> {
  if (state.checking) return state.check
  const silent = options?.silent ?? false
  if (options?.background && await isSilentCheckSuppressed()) return state.check
  if (state.checking) return state.check
  const checkFn = options?.checkFn ?? api.checkAppUpdate
  lastCheckAtMs = Date.now()
  emit({ ...state, checking: true, error: silent ? state.error : null })
  try {
    const result = await checkFn()
    let dismissedVersion = state.dismissedVersion
    if (!silent && result.updateAvailable && dismissedVersion === result.latestVersion) {
      dismissedVersion = null
      removeStored(STORAGE_KEYS.dismissedUpdateVersion)
    }
    emit({ ...state, check: result, checking: false, error: null, dismissedVersion })
    if (
      silent
      && state.autoUpdate
      && isRealDesktop()
      && result.updateAvailable
      && result.canInstall
      && state.progress.state === 'idle'
    ) {
      void downloadAppUpdate()
    }
    return result
  } catch (err) {
    emit({
      ...state,
      check: silent ? state.check : null,
      checking: false,
      error: silent ? state.error : err,
    })
    return null
  } finally {
    const retry = runnableRetryPending && monitorStarted && state.check === null && state.autoUpdate && isRealDesktop()
    runnableRetryPending = false
    if (retry) {
      if (startTimer !== null) { clearTimeout(startTimer); startTimer = null }
      void checkAppUpdate({ silent: true, background: true })
    }
  }
}

/** Starts downloading, verifying, and staging the latest signed `.app` bundle. */
export async function downloadAppUpdate(): Promise<void> {
  emit({ ...state, error: null })
  try {
    await api.downloadAppUpdate()
  } catch (err) {
    emit({ ...state, error: err })
  }
}

/** Cancels an active in-app desktop update download. */
export async function cancelAppUpdate(): Promise<void> {
  try {
    await api.cancelAppUpdate()
  } catch (err) {
    emit({ ...state, error: err })
  }
}

/** Atomically swaps the verified staged `.app` and relaunches without stopping VMs. */
export async function installAppUpdate(): Promise<void> {
  if (state.installing) return
  emit({ ...state, installing: true, error: null })
  try {
    await api.installAppUpdate()
  } catch (err) {
    emit({ ...state, installing: false, error: err })
  }
}

/** Hides the sidebar pill for `version` until a newer version ships or the user
 *  manually checks in Settings. */
export function dismissAppUpdate(version: string): void {
  writeStored(STORAGE_KEYS.dismissedUpdateVersion, version)
  emit({ ...state, dismissedVersion: version })
}

/** Clears a transient failure or cancellation back to the available/idle state. */
export function clearAppUpdateFailure(): void {
  const nextProgress: AppUpdateProgress = state.progress.state === 'failed' || state.progress.state === 'cancelled'
    ? { state: 'idle' }
    : state.progress
  emit({ ...state, progress: nextProgress, error: null })
}

/** Starts listening to backend update progress events and schedules silent
 *  background update checks on startup in the real desktop app (never in unit tests). */
export function startAppUpdateMonitor(): void {
  if (monitorStarted) return
  monitorStarted = true

  stopEvent = api.onAppUpdate(progress => {
    emit({
      ...state,
      progress,
      installing: progress.state === 'ready' ? state.installing : false,
    })
  })
  void api.appUpdateStatus().then(progress => {
    if (progress.state !== 'idle') emit({ ...state, progress })
  }, () => { /* preview or early shutdown */ })

  stopWinEngine = onWinEngineBecameRunnable(() => {
    void api.appUpdateStatus().then(progress => {
      if (progress.state !== 'idle') emit({ ...state, progress })
    }, () => {})
    if (!state.autoUpdate || !isRealDesktop() || state.check !== null) return
    if (startTimer !== null) { clearTimeout(startTimer); startTimer = null }
    if (state.checking) {
      runnableRetryPending = true
      return
    }
    void checkAppUpdate({ silent: true, background: true })
  })

  if (isRealDesktop()) {
    startSchedule(INITIAL_DELAY_MS)
  } else if (isPreviewUpdateDemo()) {
    void checkAppUpdate({ silent: true })
  }
}

/** Test-only helper to reset the singleton store between unit test cases. */
export function resetAppUpdateStoreForTest(override?: Partial<AppUpdateState>): void {
  stopEvent?.()
  stopEvent = null
  stopWinEngine?.()
  stopWinEngine = null
  stopSchedule()
  lastCheckAtMs = 0
  monitorStarted = false
  runnableRetryPending = false
  envSuppressedGen += 1
  envSuppressedCache = null
  envSuppressedPending = null
  emit({ ...initialState(), dismissedVersion: null, autoUpdate: true, ...override })
}

export function useAppUpdate() {
  const snap = useSyncExternalStore(subscribe, getSnapshot, getSnapshot)
  const latestVersion = snap.progress.state === 'downloading'
    || snap.progress.state === 'verifying'
    || snap.progress.state === 'ready'
    || snap.progress.state === 'failed'
    ? snap.progress.version
    : (snap.check?.updateAvailable ? snap.check.latestVersion : null)
  const dismissed = Boolean(
    latestVersion
    && snap.dismissedVersion === latestVersion
    && (snap.progress.state === 'idle' || snap.progress.state === 'cancelled'),
  )
  return {
    ...snap,
    latestVersion,
    dismissed,
    checkNow: checkAppUpdate,
    download: downloadAppUpdate,
    cancel: cancelAppUpdate,
    install: installAppUpdate,
    dismiss: dismissAppUpdate,
    clearFailure: clearAppUpdateFailure,
    setAutoUpdate,
  }
}
