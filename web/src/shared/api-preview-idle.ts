/* Sample idle status & per-profile `keep_awake` / `snooze` for browser preview. */
import type { IdleApi, IdleStatus, ProfileDetail, ProfileState, StopReason } from './api-types'

const DEFAULT_STOP_MINUTES = 30
const PREVIEW_IDLE_MINUTES = 18

const keepAwakeIds = new Set<string>()
const idleById = new Map<string, IdleStatus>()
const stopReasonById = new Map<string, { reason: StopReason; batteryPercent?: number }>([
  ['personal', { reason: 'idle' }],
])

function nowSec(): number {
  return Math.floor(Date.now() / 1000)
}

function seedIdle(): void {
  if (idleById.size > 0) return
  idleById.set('client-a', { state: 'idle', stopAtS: nowSec() + PREVIEW_IDLE_MINUTES * 60 })
}

export function previewKeepAwake(id: string): boolean {
  return keepAwakeIds.has(id)
}

export function previewIdleOf(id: string, state: ProfileState, isDirect: boolean): IdleStatus | undefined {
  if (isDirect || state !== 'running') return undefined
  seedIdle()
  if (keepAwakeIds.has(id)) return { state: 'keep_awake' }
  return idleById.get(id) ?? { state: 'active', lastReason: 'network' }
}

export function previewStopOf(id: string, state: ProfileState): {
  stoppedIdle?: boolean
  stopReason?: StopReason
  stopBatteryPercent?: number
} {
  if (state !== 'stopped') return {}
  const stop = stopReasonById.get(id)
  if (!stop) return {}
  return {
    ...(stop.reason === 'idle' ? { stoppedIdle: true } : {}),
    stopReason: stop.reason,
    ...(stop.batteryPercent !== undefined ? { stopBatteryPercent: stop.batteryPercent } : {}),
  }
}

export function previewIdleOnState(id: string, state: ProfileState, isDirect: boolean): void {
  if (state === 'starting' || state === 'running' || state === 'stopping') {
    stopReasonById.delete(id)
  }
  if (isDirect || state !== 'running') {
    idleById.delete(id)
    return
  }
  idleById.set(id, keepAwakeIds.has(id) ? { state: 'keep_awake' } : { state: 'active', lastReason: 'network' })
}

export function previewIdleApi(deps: {
  isRunning: (id: string) => boolean
  isDirect: (id: string) => boolean
  notify: () => void
  found: (id: string) => Promise<ProfileDetail>
  later: <T>(value: T) => Promise<T>
}): IdleApi<ProfileDetail> {
  return {
    setProfileKeepAwake(id, keepAwake) {
      if (keepAwake) keepAwakeIds.add(id)
      else keepAwakeIds.delete(id)
      if (deps.isRunning(id) && !deps.isDirect(id)) {
        idleById.set(
          id,
          keepAwake
            ? { state: 'keep_awake' }
            : { state: 'idle', stopAtS: nowSec() + DEFAULT_STOP_MINUTES * 60 },
        )
      }
      deps.notify()
      return deps.found(id)
    },
    snoozeProfileIdle(id, minutes) {
      if (deps.isRunning(id) && !deps.isDirect(id) && !keepAwakeIds.has(id)) {
        const mins = Math.max(1, Math.round(minutes))
        idleById.set(id, { state: 'idle', lastReason: 'snooze', stopAtS: nowSec() + mins * 60 })
        deps.notify()
      }
      return deps.later(undefined)
    },
  }
}
