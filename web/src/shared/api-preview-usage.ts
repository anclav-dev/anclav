/* The preview's use of the machines (`api-preview-settings.ts`): what each
   running sample profile takes over time, as a smooth made-up curve of the
   time and the profile (no randomness), so the live readings and the 15
   minutes of history the app would have kept agree, and a chart is full the
   moment it opens — as in the app, where the history is kept outside the page. */
import type { Usage, UsageSample, Use } from './api-types'
import { MIB } from './format'

const STEP_MS = 2000
const SPAN_MS = 15 * 60_000
/** The preview's computer: its logical cores. */
const CORES = 10

function phaseOf(id: string): number {
  let h = 7
  for (const c of id) h = (h * 31 + c.charCodeAt(0)) % 997
  return (h / 997) * Math.PI * 2
}

/** Machine `id`'s use at `at` (ms since 1970). */
export function previewUse(id: string, at: number): Use {
  const p = phaseOf(id)
  const s = at / 1000
  const cpu = 1.5 + 4 * (0.5 + 0.5 * Math.sin(s / 37 + p)) + (Math.sin(s / 7 + p * 3) > 0.92 ? 6 : 0)
  const memory = Math.round((420 + 60 * Math.sin(s / 290 + p) + 15 * Math.sin(s / 23 + p)) * MIB)
  return { memory, cpu: Math.round(cpu * 10) / 10, up: 7_500 + Math.floor(s % 3600) }
}

const add = (a: Use, b: Use): Use => ({ memory: a.memory + b.memory, cpu: (a.cpu ?? 0) + (b.cpu ?? 0) })

/** The meter's reading now for the running sample profiles `ids`. */
export function previewUsage(ids: readonly string[], at: number): Usage {
  const machines = Object.fromEntries(ids.map(id => [id, previewUse(id, at)]))
  const app: Use = { memory: 23 * MIB, cpu: 0.2 }
  const sum = ids.reduce<Use>((n, id) => add(n, machines[id]), { memory: 0, cpu: 0 })
  return { machines, app, total: add(sum, app), cores: CORES }
}

/** The kept history: machine `id`'s 15 minutes, a reading each 2 s, or with no
 *  `id` the running machines' sum (`ids`); none for a machine not running. */
export function previewUsageHistory(id: string | null, ids: readonly string[], now: number): UsageSample[] {
  if (id !== null && !ids.includes(id)) return []
  const last = Math.floor(now / STEP_MS) * STEP_MS
  const out: UsageSample[] = []
  for (let at = last - SPAN_MS + STEP_MS; at <= last; at += STEP_MS) {
    const use = id === null
      ? ids.reduce<Use>((n, one) => add(n, previewUse(one, at)), { memory: 0, cpu: 0 })
      : previewUse(id, at)
    out.push({ at, cpu: use.cpu, memory: use.memory })
  }
  return out
}
