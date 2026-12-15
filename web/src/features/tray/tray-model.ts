/* The menu bar window as plain data: which profiles show as running
   machines (with what they use, on scales of their own limits) and which as
   the rest, Anclav's total, and each machine's last half minute of load.
   The numbers are the app's meter (`usage`: each VMM's footprint and CPU,
   ADR 0014). */
import type { IdleStatus, ProfileState, ProfileSummary, ServerMode, Usage, Use } from '~/shared/api'
import type { LiveBar } from '~/shared/ui/live-bars'

/** Half a minute of samples, one a second. */
export const HISTORY = 30
const PERCENT = 100
const MIB = 1024 * 1024

/** A machine is up (it uses this computer) in these states. */
const UP: ReadonlySet<ProfileState> = new Set(['starting', 'running', 'stopping'])

export type TrayRow = {
  id: string
  name: string
  state: ProfileState
  runtimeMode?: ServerMode
  keepAwake?: boolean
  idle?: IdleStatus
  /** What it uses now; none before the first reading. */
  use: Use | null
  /** The most its CPU can be (percent of one core) and its memory (bytes). */
  cpuMax: number
  memoryMax: number
}

export type TrayModel = { up: TrayRow[]; down: TrayRow[]; total: Use | null }

const byName = (a: TrayRow, b: TrayRow) => a.name.localeCompare(b.name, undefined, { numeric: true })

export function trayModel(profiles: readonly ProfileSummary[], usage: Usage | null): TrayModel {
  const rows = profiles.map((p): TrayRow => ({
    id: p.id,
    name: p.name,
    state: p.state,
    runtimeMode: p.runtimeMode,
    keepAwake: p.keepAwake,
    idle: p.idle,
    use: usage?.machines[p.id] ?? null,
    cpuMax: Math.max(1, p.hardware.cores) * PERCENT,
    memoryMax: Math.max(1, p.hardware.memoryMib) * MIB,
  }))
  return {
    up: rows.filter(r => UP.has(r.state)).sort(byName),
    down: rows.filter(r => !UP.has(r.state)).sort(byName),
    total: usage?.total ?? null,
  }
}

/** Each machine's load so far, by profile id. */
export type Loads = Record<string, { cpu: LiveBar[]; memory: LiveBar[] }>

const clamp = (v: number) => Math.min(1, Math.max(0, v))

function push(bars: LiveBar[], bar: LiveBar): LiveBar[] {
  return [...bars.slice(Math.max(0, bars.length - HISTORY + 1)), bar]
}

/** `loads` with reading `seq` added for every machine that is up; the ones
 *  no longer up are forgotten. */
export function addReading(loads: Loads, model: TrayModel, seq: number): Loads {
  const next: Loads = {}
  for (const r of model.up) {
    if (!r.use) continue
    const had = loads[r.id] ?? { cpu: [], memory: [] }
    // The meter has no CPU share on its first reading of a machine.
    const cpu = r.use.cpu
    next[r.id] = {
      cpu: cpu === undefined ? had.cpu : push(had.cpu, { seq, share: clamp(cpu / r.cpuMax) }),
      memory: push(had.memory, { seq, share: clamp(r.use.memory / r.memoryMax) }),
    }
  }
  return next
}
