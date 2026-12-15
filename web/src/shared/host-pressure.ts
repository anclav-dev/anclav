/* Host memory, CPU, and disk pressure store with T3 Code dismissal semantics.
   Polls `host_pressure` every 15 s strictly while the main window is visible
   (`!document.hidden`), pausing when hidden and refreshing on `visibilitychange`. */
import { useSyncExternalStore } from 'react'

import { api, type HostPressure, type PressureKind } from './api'
import { STORAGE_KEYS, readStored, writeStoredJson, type StorageLike } from './storage'

export const HOST_PRESSURE_POLL_MS = 15_000
const HOUR_MS = 3_600_000
export const PRESSURE_KINDS: readonly PressureKind[] = ['memory', 'cpu', 'disk']

export type DismissMode = 'untilClear' | 'hour' | 'tomorrow'
export interface DismissalEntry { kind: PressureKind; since: number | null; until: number | null }
export interface HostPressureState { pressure: HostPressure | null; dismissals: DismissalEntry[]; nowMs: number }
export interface HostPressureMonitorOptions {
  fetchFn?: () => Promise<HostPressure>
  intervalMs?: number
  storage?: StorageLike | null
}

const isPressureKind = (v: unknown): v is PressureKind => v === 'memory' || v === 'cpu' || v === 'disk'
const isNumOrNull = (v: unknown): v is number | null => v === null || (typeof v === 'number' && Number.isFinite(v))

export function readDismissals(storage?: StorageLike | null): DismissalEntry[] {
  const raw = readStored(STORAGE_KEYS.hostPressureDismissed, storage)
  if (!raw) return []
  try {
    const parsed: unknown = JSON.parse(raw)
    if (!Array.isArray(parsed)) return []
    const out: DismissalEntry[] = []
    for (const item of parsed) {
      if (!item || typeof item !== 'object') continue
      const e = item as Record<string, unknown>
      if (isPressureKind(e.kind) && isNumOrNull(e.since) && isNumOrNull(e.until)
        && ((e.since !== null && e.until === null) || (e.since === null && e.until !== null))) {
        out.push({ kind: e.kind, since: e.since, until: e.until })
      }
    }
    return out
  } catch { return [] }
}

export function tomorrowMorningMs(nowMs: number): number {
  const d = new Date(nowMs)
  d.setDate(d.getDate() + 1)
  d.setHours(9, 0, 0, 0)
  return d.getTime()
}

function isKindDismissed(kind: PressureKind, pressure: HostPressure, dismissals: readonly DismissalEntry[], nowMs: number): boolean {
  const currentSince = pressure.severeSince[kind] ?? null
  return dismissals.some(e => e.kind === kind && (e.until === null ? e.since !== null && e.since === currentSince : nowMs < e.until))
}

/** Severe pressure kinds currently active and not suppressed by dismissals. */
export function activeSevereKinds(pressure: HostPressure | null, dismissals: readonly DismissalEntry[], nowMs = Date.now()): PressureKind[] {
  if (!pressure) return []
  return PRESSURE_KINDS.filter(k => pressure[k] === 'severe' && !isKindDismissed(k, pressure, dismissals, nowMs))
}

/** Builds, persists, and applies dismissal entries for `kinds`. */
export function dismissPressure(
  kinds: readonly PressureKind[],
  pressure: HostPressure,
  mode: DismissMode,
  nowMs = Date.now(),
  storage: StorageLike | null | undefined = activeStorage,
): DismissalEntry[] {
  const replace = new Set(kinds)
  const kept = state.dismissals.filter(e => !replace.has(e.kind) && (e.until === null || nowMs < e.until))
  const added: DismissalEntry[] = kinds.map(kind => {
    if (mode === 'untilClear') {
      const since = pressure.severeSince[kind] ?? null
      return since !== null ? { kind, since, until: null } : { kind, since: null, until: nowMs + HOUR_MS }
    }
    return { kind, since: null, until: mode === 'hour' ? nowMs + HOUR_MS : tomorrowMorningMs(nowMs) }
  })
  const next = [...kept, ...added]
  writeStoredJson(STORAGE_KEYS.hostPressureDismissed, next, storage)
  emit({ ...state, dismissals: next, nowMs })
  return next
}

const listeners = new Set<() => void>()
let activeStorage: StorageLike | null | undefined
let state: HostPressureState = { pressure: null, dismissals: [], nowMs: Date.now() }
let monitorActive = false
let pollTimer: number | null = null
let stopVisibility: (() => void) | null = null
let fetchCurrent: () => Promise<HostPressure> = () => api.hostPressure()
let inFlight = false
let generation = 0

function emit(next: HostPressureState): void {
  state = next
  for (const listener of listeners) listener()
}
const subscribe = (listener: () => void) => { listeners.add(listener); return () => { listeners.delete(listener) } }
const getSnapshot = (): HostPressureState => state

function stopPollingTimer(): void {
  if (pollTimer !== null) { window.clearInterval(pollTimer); pollTimer = null }
}

export async function refreshHostPressure(): Promise<void> {
  if (inFlight) return
  const gen = generation
  inFlight = true
  try {
    const pressure = await fetchCurrent()
    if (gen !== generation) return
    const nowMs = Date.now()
    const dismissals = state.dismissals.filter(e =>
      e.until === null
        ? pressure[e.kind] === 'severe' && e.since !== null && pressure.severeSince[e.kind] === e.since
        : nowMs < e.until)
    if (dismissals.length !== state.dismissals.length) {
      writeStoredJson(STORAGE_KEYS.hostPressureDismissed, dismissals, activeStorage)
    }
    emit({ pressure, dismissals, nowMs })
  } catch { /* transient IPC errors stay silent; next tick retries */ } finally {
    if (gen === generation) inFlight = false
  }
}

/** Starts visibility-aware 15 s host pressure polling (main window only). */
export function startHostPressureMonitor(options?: HostPressureMonitorOptions): () => void {
  if (monitorActive) return stopHostPressureMonitor
  monitorActive = true
  activeStorage = options && 'storage' in options ? options.storage : undefined
  fetchCurrent = options?.fetchFn ?? (() => api.hostPressure())
  const intervalMs = options?.intervalMs ?? HOST_PRESSURE_POLL_MS
  emit({ ...state, dismissals: readDismissals(activeStorage), nowMs: Date.now() })

  const startTimer = () => {
    if (pollTimer !== null || (typeof document !== 'undefined' && document.hidden)) return
    pollTimer = window.setInterval(() => { void refreshHostPressure() }, intervalMs)
  }
  const onVisibility = () => {
    if (document.hidden) stopPollingTimer()
    else { void refreshHostPressure(); startTimer() }
  }

  if (typeof document === 'undefined' || !document.hidden) { void refreshHostPressure(); startTimer() }
  if (typeof document !== 'undefined') {
    document.addEventListener('visibilitychange', onVisibility)
    stopVisibility = () => document.removeEventListener('visibilitychange', onVisibility)
  }
  return stopHostPressureMonitor
}

export function stopHostPressureMonitor(): void {
  stopPollingTimer()
  stopVisibility?.()
  stopVisibility = null
  monitorActive = false
  generation += 1; inFlight = false
}

/** Test-only helper to reset the singleton store and stop active timers. */
export function resetHostPressureForTest(override?: Partial<HostPressureState>, storage?: StorageLike | null): void {
  stopHostPressureMonitor()
  activeStorage = storage
  fetchCurrent = () => api.hostPressure()
  emit({ pressure: override?.pressure ?? null, dismissals: override?.dismissals ?? readDismissals(storage), nowMs: override?.nowMs ?? Date.now() })
}

export function useHostPressure() {
  const snap = useSyncExternalStore(subscribe, getSnapshot, getSnapshot)
  const activeKinds = activeSevereKinds(snap.pressure, snap.dismissals, snap.nowMs)
  return {
    pressure: snap.pressure,
    activeKinds,
    dismiss: (mode: DismissMode) => { if (snap.pressure && activeKinds.length > 0) dismissPressure(activeKinds, snap.pressure, mode) },
    refresh: refreshHostPressure,
  }
}
