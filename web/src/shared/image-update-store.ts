/* Startup & on-demand guest-image update check and reactive store shared by
   the sidebar banner and Settings → General → System image. Startup runs at
   most one lightweight manifest check per session (respecting the automatic-
   updates toggle, zero background polling, zero automatic download) and never
   fires before a local guest image is installed (`ImageGate` owns first-run). */
import { useSyncExternalStore } from 'react'

import { api, CoreError, type ImageDownload, type ImageOffer } from './api'
import { t } from './i18n'
import { STORAGE_KEYS, readStored, removeStored, writeStored, type StorageLike } from './storage'
import { showToast } from './ui/toast'
import { onWinEngineBecameRunnable } from './win-engine-store'

export type ImageUpdateStep = 'download' | 'check' | 'import'

export type ImageUpdateState =
  | { phase: 'idle' }
  | { phase: 'available'; imageId: string; bytes: number | null }
  | { phase: 'downloading'; imageId: string; bytes: number | null; step: ImageUpdateStep; done: number; total: number }
  | { phase: 'failed'; imageId: string; bytes: number | null; error: unknown }
  | { phase: 'cancelled'; imageId: string; bytes: number | null }

export type ImageCheckedResult = {
  current: string | null
  upToDate: boolean
  error?: unknown
}

export type ImageUpdateSnapshot = {
  state: ImageUpdateState
  checking: boolean
  checkedResult: ImageCheckedResult | null
}

export type ImageUpdateInitOptions = {
  offerFn?: () => Promise<ImageOffer>
  onDownload?: (listener: (download: ImageDownload) => void) => () => void
  downloadFn?: () => Promise<void>
  cancelFn?: () => Promise<void>
  storage?: StorageLike | null
  autoDownload?: boolean
}

const listeners = new Set<() => void>()
const defaultDeps = () => ({
  onDownload: api.onImageDownload, downloadFn: api.imageDownload, cancelFn: api.imageDownloadCancel,
  storage: undefined as StorageLike | null | undefined,
})

let snap: ImageUpdateSnapshot = { state: { phase: 'idle' }, checking: false, checkedResult: null }
let checkedInSession = false
let checkingStartup = false
let startupRetryPending = false
let tracked: { imageId: string; bytes: number | null } | null = null
let startedHere = false
let autoDownloadEnabled = false
const autoStartedIds = new Set<string>()
let stopEvent: (() => void) | null = null
let stopWinEngine: (() => void) | null = null
let deps = defaultDeps()

function emit(patch: Partial<ImageUpdateSnapshot>): void {
  snap = { ...snap, ...patch }
  for (const listener of listeners) listener()
}

const subscribe = (listener: () => void) => {
  listeners.add(listener)
  return () => { listeners.delete(listener) }
}
const getSnapshot = (): ImageUpdateSnapshot => snap
const isRealDesktop = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window
const isWinEngineNotReadyError = (error: unknown): boolean => {
  if (error instanceof CoreError) {
    const code: string = error.code
    if (code === 'engine_not_ready' || code === 'engine_disconnected') return true
    const detail = error.params.detail ?? ''
    if (/WSL2 engine (is not running|disconnected)/i.test(detail)) return true
  }
  const msg = error instanceof Error ? error.message : String(error)
  return /WSL2 engine (is not running|disconnected)/i.test(msg)
}
const isPreviewUpdateDemo = () => {
  if (typeof window === 'undefined') return false
  const params = new URLSearchParams(window.location.search)
  return params.get('preview-update') === '1'
    || params.get('updateDemo') === '1'
    || params.get('imageUpdate') === '1'
}

function clearTracking(checkedResult?: ImageCheckedResult | null): void {
  startedHere = false
  tracked = null
  emit(checkedResult !== undefined ? { state: { phase: 'idle' }, checkedResult } : { state: { phase: 'idle' } })
}

function handleDownloadEvent(download: ImageDownload): void {
  if (!tracked && !startedHere) return
  const imageId = tracked?.imageId ?? ''
  const bytes = tracked?.bytes ?? null
  if (download.state === 'running') {
    emit({ state: { phase: 'downloading', imageId, bytes, step: download.step, done: download.done, total: download.total } })
    return
  }
  if (download.state === 'done') {
    const notify = startedHere
    clearTracking({ current: download.image, upToDate: true })
    if (notify) showToast(t('System image updated. Restart a profile to apply it.'), 'success')
    return
  }
  if (download.state === 'upToDate') {
    clearTracking({ current: snap.checkedResult?.current ?? null, upToDate: true })
    return
  }
  startedHere = false
  if (download.state === 'failed') {
    emit({ state: { phase: 'failed', imageId, bytes, error: new CoreError(download.error) } })
    return
  }
  emit({ state: { phase: 'cancelled', imageId, bytes } })
}

function applyDeps(options?: ImageUpdateInitOptions): void {
  if (options && 'storage' in options) deps.storage = options.storage
  if (options?.onDownload) { stopEvent?.(); stopEvent = null; deps.onDownload = options.onDownload }
  if (options?.downloadFn) deps.downloadFn = options.downloadFn
  if (options?.cancelFn) deps.cancelFn = options.cancelFn
  if (!stopEvent) stopEvent = deps.onDownload(handleDownloadEvent)
}

function applyOffer(offer: ImageOffer, manual: boolean): void {
  if (offer.download?.state === 'running' && (manual || offer.current !== null)) {
    const imageId = offer.image ?? ''
    tracked = { imageId, bytes: offer.bytes }
    const { step, done, total } = offer.download
    emit({
      checking: false,
      checkedResult: { current: offer.current, upToDate: false },
      state: { phase: 'downloading', imageId, bytes: offer.bytes, step, done, total },
    })
    return
  }
  if (offer.current === null) {
    if (manual) emit({ checking: false, checkedResult: { current: null, upToDate: false }, state: { phase: 'idle' } })
    return
  }
  if (offer.state === 'available' && offer.image) {
    const dismissed = readStored(STORAGE_KEYS.imageUpdateDismissed, deps.storage) === offer.image
    if (manual && dismissed) removeStored(STORAGE_KEYS.imageUpdateDismissed, deps.storage)
    if (!manual && dismissed) return
    tracked = { imageId: offer.image, bytes: offer.bytes }
    emit({
      checking: false,
      checkedResult: { current: offer.current, upToDate: false },
      state: { phase: 'available', imageId: offer.image, bytes: offer.bytes },
    })
    if (autoDownloadEnabled && !autoStartedIds.has(offer.image)) {
      autoStartedIds.add(offer.image)
      void startDownload()
    }
    return
  }
  if (manual) {
    tracked = null
    emit({
      checking: false,
      checkedResult: { current: offer.current, upToDate: offer.state === 'upToDate' },
      state: { phase: 'idle' },
    })
  }
}

/** Enables or disables automatic guest-image download; if an update is
 *  already waiting and hasn't been auto-started yet, begins downloading it. */
export function setAutoUpdateImages(enabled: boolean): void {
  autoDownloadEnabled = enabled
  if (enabled && snap.state.phase === 'available' && !autoStartedIds.has(snap.state.imageId)) {
    autoStartedIds.add(snap.state.imageId)
    void startDownload()
  }
}

/** Performs one lightweight guest-image manifest check per session. Stays
 *  hidden when no local image is installed yet; only auto-downloads when
 *  `autoUpdateImages` is enabled in app settings. */
export async function initImageUpdateCheck(options?: ImageUpdateInitOptions): Promise<void> {
  if (checkedInSession || checkingStartup) return
  if (!options?.offerFn && !isRealDesktop() && !isPreviewUpdateDemo()) return
  const storage = options && 'storage' in options ? options.storage : undefined
  if (readStored(STORAGE_KEYS.autoUpdate, storage) === '0') return

  if (!options?.offerFn && isRealDesktop() && !stopWinEngine) {
    stopWinEngine = onWinEngineBecameRunnable(() => {
      if (checkedInSession) return
      if (checkingStartup) {
        startupRetryPending = true
        return
      }
      void initImageUpdateCheck()
    })
  }

  checkingStartup = true
  try {
    applyDeps(options)
    let appSettingsNotReady = false
    if (options?.autoDownload !== undefined) {
      autoDownloadEnabled = options.autoDownload
    } else if (!options?.offerFn && isRealDesktop()) {
      try {
        autoDownloadEnabled = Boolean((await api.appSettings()).autoUpdateImages)
      } catch (err) {
        autoDownloadEnabled = false
        appSettingsNotReady = isWinEngineNotReadyError(err)
      }
    }
    let offer: ImageOffer
    try { offer = await (options?.offerFn ?? api.imageOffer)() } catch { return }
    if (appSettingsNotReady) {
      // Do not lock `checkedInSession = true` with a stale `autoDownloadEnabled = false`:
      // `onWinEngineBecameRunnable` (or an already-queued `startupRetryPending`) will re-run
      // once the WSL2 engine is runnable so the real `autoUpdateImages` setting applies.
      return
    }
    checkedInSession = true
    applyOffer(offer, false)
  } finally {
    const retry = startupRetryPending && !checkedInSession
    checkingStartup = false
    startupRetryPending = false
    if (retry) void initImageUpdateCheck()
  }
}

/** Explicit user-triggered check (Settings → General → System image). Always
 *  runs regardless of automatic-updates preference, prior checks, or dismissal. */
export async function checkImageUpdateNow(options?: ImageUpdateInitOptions): Promise<void> {
  if (snap.checking) return
  applyDeps(options)
  emit({ checking: true, checkedResult: null })
  try {
    const offer = await (options?.offerFn ?? api.imageOffer)()
    applyOffer(offer, true)
  } catch (err) {
    emit({ checking: false, checkedResult: { current: snap.checkedResult?.current ?? null, upToDate: false, error: err } })
  }
}

/** Starts downloading and installing the offered guest image on user click. */
export async function startDownload(): Promise<void> {
  const cur = snap.state
  if (cur.phase !== 'available' && cur.phase !== 'cancelled' && cur.phase !== 'failed') return
  const { imageId, bytes } = cur
  tracked = { imageId, bytes }
  startedHere = true
  if (!stopEvent) stopEvent = deps.onDownload(handleDownloadEvent)
  emit({ state: { phase: 'downloading', imageId, bytes, step: 'download', done: 0, total: bytes ?? 0 } })
  try {
    await deps.downloadFn()
  } catch (err) {
    startedHere = false
    emit({ state: { phase: 'failed', imageId, bytes, error: err } })
  }
}

/** Cancels an active guest image download (partial bytes stay for resume). */
export async function cancelDownload(): Promise<void> {
  const cur = snap.state
  if (cur.phase !== 'downloading') return
  try {
    await deps.cancelFn()
  } catch (err) {
    startedHere = false
    emit({ state: { phase: 'failed', imageId: cur.imageId, bytes: cur.bytes, error: err } })
  }
}

/** Hides the sidebar banner for this image id until a newer image ships. */
export function dismiss(): void {
  const imageId = snap.state.phase === 'idle' ? tracked?.imageId : snap.state.imageId
  if (imageId) writeStored(STORAGE_KEYS.imageUpdateDismissed, imageId, deps.storage)
  clearTracking()
}

/** Clears an inline failure back to the available popover state. */
export function clearFailure(): void {
  const cur = snap.state
  if (cur.phase === 'failed') emit({ state: { phase: 'available', imageId: cur.imageId, bytes: cur.bytes } })
}

/** Test-only helper to reset the singleton store between unit test cases. */
export function resetImageUpdateStoreForTest(
  override?: ImageUpdateState,
  overrides?: Pick<ImageUpdateInitOptions, 'downloadFn' | 'cancelFn' | 'onDownload' | 'storage'> & {
    checking?: boolean
    checkedResult?: ImageCheckedResult | null
  },
): void {
  stopEvent?.()
  stopEvent = null
  stopWinEngine?.()
  stopWinEngine = null
  checkedInSession = false
  checkingStartup = false
  startupRetryPending = false
  startedHere = false
  autoDownloadEnabled = false
  autoStartedIds.clear()
  deps = { ...defaultDeps(), ...overrides }
  const next: ImageUpdateState = override ?? { phase: 'idle' }
  tracked = next.phase === 'idle' ? null : { imageId: next.imageId, bytes: next.bytes }
  emit({
    state: next,
    checking: overrides?.checking ?? false,
    checkedResult: overrides?.checkedResult ?? null,
  })
}

export function useImageUpdate() {
  const current = useSyncExternalStore(subscribe, getSnapshot, getSnapshot)
  return {
    state: current.state,
    checking: current.checking,
    checkedResult: current.checkedResult,
    checkNow: checkImageUpdateNow,
    startDownload,
    cancelDownload,
    dismiss,
    clearFailure,
  }
}
