/* What the machines and the app use of this computer now, read from the core
   every two seconds while a page that shows it is open and the window is seen;
   nothing at all while the window is hidden or no such page is open. The pages
   that show it share one reader and a bounded history ring buffer so sparklines
   stay intact across page switches. */
import { useSyncExternalStore } from 'react'

import { api } from '../api'
import type { Usage } from '../api-types'

const EVERY_MS = 2000

/** Maximum number of recent usage samples kept in memory for micro-charts. */
export const MAX_HISTORY = 24

/** One compact point in the shared usage history ring buffer. */
export type UsageSample = {
  machineCpu: number
  machineMem: number
  appCpu: number
  appMem: number
}

const nonNegative = (v: number | undefined) => (v !== undefined && Number.isFinite(v) && v > 0 ? v : 0)

/** Projects a full `Usage` reading into one flat sample for sparklines. */
export function toUsageSample(usage: Usage): UsageSample {
  const machines = Object.values(usage.machines)
  let machineCpu = 0
  let machineMem = 0
  for (const m of machines) {
    machineCpu += nonNegative(m.cpu)
    machineMem += nonNegative(m.memory)
  }
  return {
    machineCpu,
    machineMem,
    appCpu: nonNegative(usage.app.cpu),
    appMem: nonNegative(usage.app.memory),
  }
}

/** Appends `sample` to `prev`, keeping at most `max` oldest-first entries. */
export function appendUsageHistory(
  prev: readonly UsageSample[],
  sample: UsageSample,
  max = MAX_HISTORY,
): UsageSample[] {
  const cap = Number.isFinite(max) ? Math.floor(max) : MAX_HISTORY
  if (cap <= 0) return []
  const next = prev.length >= cap ? prev.slice(prev.length - cap + 1) : prev.slice()
  next.push(sample)
  return next
}

let last: Usage | null = null
let history: readonly UsageSample[] = []
const listeners = new Set<() => void>()
let timer: ReturnType<typeof setTimeout> | null = null
let asking = false

const wanted = () => listeners.size > 0 && !document.hidden
const getUsage = () => last
const getHistory = () => history

function read() {
  timer = null
  if (asking || !wanted()) return
  asking = true
  api.usage()
    .then(u => {
      last = u
      history = appendUsageHistory(history, toUsageSample(u))
      for (const l of listeners) l()
    }, () => undefined)
    .finally(() => {
      asking = false
      if (wanted() && timer === null) timer = setTimeout(read, EVERY_MS)
    })
}

function stop() {
  if (timer !== null) clearTimeout(timer)
  timer = null
}

function onVisibility() {
  if (document.hidden) stop()
  else if (timer === null) read()
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener)
  if (listeners.size === 1) {
    document.addEventListener('visibilitychange', onVisibility)
    read()
  }
  return () => {
    listeners.delete(listener)
    if (listeners.size === 0) {
      document.removeEventListener('visibilitychange', onVisibility)
      stop()
    }
  }
}

/** The last reading (none before the first), kept fresh while mounted. */
export function useUsage(): Usage | null {
  return useSyncExternalStore(subscribe, getUsage, getUsage)
}

/** Recent usage samples (oldest first, capped at `MAX_HISTORY`), preserved across routes. */
export function useUsageHistory(): readonly UsageSample[] {
  return useSyncExternalStore(subscribe, getHistory, getHistory)
}
