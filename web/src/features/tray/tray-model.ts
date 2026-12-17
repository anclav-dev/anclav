/* The menu bar window as plain data: which profiles show as running
   machines (with what they use, on scales of their own limits) and which as
   the rest, and Anclav's total.
   The numbers are the app's meter (`usage`: each VMM's footprint and CPU,
   ADR 0014). */
import type { IdleStatus, ProfileState, ProfileSummary, ServerMode, Usage, Use } from '~/shared/api'
import { machineCpuShare } from '~/shared/cpu-share'
import { MIB } from '~/shared/format'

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
  /** Its cores and the most its memory can be (bytes). */
  cores: number
  memoryMax: number
  /** Its processor now as a share of its own cores (`machineCpuShare`); none before the meter's second reading. */
  cpuShare: number | null
}

export type TrayModel = { up: TrayRow[]; down: TrayRow[]; total: Use | null }

const NO_CORES = 0

function cpuShareOf(cpu: number | undefined, cores: number, hostCores: number): number | null {
  return cpu === undefined ? null : machineCpuShare(cpu, cores, hostCores)
}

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
    cores: p.hardware.cores,
    memoryMax: Math.max(1, p.hardware.memoryMib) * MIB,
    cpuShare: cpuShareOf(usage?.machines[p.id]?.cpu, p.hardware.cores, usage?.cores ?? NO_CORES),
  }))
  return {
    up: rows.filter(r => UP.has(r.state)).sort(byName),
    down: rows.filter(r => !UP.has(r.state)).sort(byName),
    total: usage?.total ?? null,
  }
}
