/* The charts' data over time (`TimeChart`): a machine's use — or all running
   machines together — over the last minutes as the app kept it
   (`api.usageHistory`, 15 minutes, outside the page), then each new reading
   of the meter while the chart shows (`useUsage`) — so a chart shows the past
   at once and moves on live. Used by the top bar's memory popover (values as
   shares of what the machine has: its processor of its own cores,
   `machineCpuShare`, its memory of what it was given) and the Overview's
   CPU and RAM cards. */
import { useEffect, useState } from 'react'

import { api, type Hardware, type Usage, type Use, type UsageSample } from '~/shared/api'
import { machineCpuShare } from '~/shared/cpu-share'
import { lastUsageAt } from '~/shared/lib/use-usage'
import type { TimePoint } from '~/shared/time-chart-model'
import { MIB } from '~/shared/format'


/** The memory it takes as a share of what it was given. */
export function machineMemoryShare(memory: number, hardware: Hardware): number {
  return Math.min(1, Math.max(0, memory / (Math.max(1, hardware.memoryMib) * MIB)))
}

/** All running machines together in one reading, as the app keeps their sum:
 *  memory added up, processor added up (none while none has a share yet). */
export function machinesSum(usage: Usage): Use {
  const all = Object.values(usage.machines)
  const shares = all.filter(m => m.cpu !== undefined)
  return {
    memory: all.reduce((n, m) => n + m.memory, 0),
    cpu: all.length === 0 ? 0 : shares.length === 0 ? undefined : shares.reduce((n, m) => n + (m.cpu ?? 0), 0),
  }
}

/** The samples as the charts' points. `hostCores`: `Usage.cores`. */
export function historyPoints(samples: readonly UsageSample[], hardware: Hardware, hostCores: number): {
  cpu: TimePoint[]
  memory: TimePoint[]
} {
  const cpu: TimePoint[] = []
  const memory: TimePoint[] = []
  for (const s of samples) {
    if (s.cpu !== undefined) cpu.push({ at: s.at, value: machineCpuShare(s.cpu, hardware.cores, hostCores) })
    memory.push({ at: s.at, value: machineMemoryShare(s.memory, hardware) })
  }
  return { cpu, memory }
}

/** How far back the popover keeps samples, as the app does (its 15 minutes). */
export const KEPT_MS = 15 * 60_000

/** `samples` with a live reading added (none when it is not newer), and what
 *  is older than [`KEPT_MS`] dropped, so a popover left open stays small. */
export function withReading(samples: readonly UsageSample[], use: Use, at: number): UsageSample[] {
  const last = samples.at(-1)
  const kept = samples.filter(s => at - s.at <= KEPT_MS)
  if (last && at <= last.at) return kept
  return [...kept, { at, cpu: use.cpu, memory: use.memory }]
}

/** A machine's kept history (`id`; null: all running machines together),
 *  then each live reading `use` (timed by the meter; a new object per reading);
 *  `now` is the newest moment. */
export function useKeptHistory(profileId: string | null, use: Use | undefined): { samples: UsageSample[]; now: number } {
  const [held, setHeld] = useState<{ id: string | null; samples: UsageSample[]; at: Use | null; now: number }>(
    () => ({ id: profileId, samples: [], at: null, now: lastUsageAt() }),
  )
  useEffect(() => {
    let live = true
    api.usageHistory(profileId).then(kept => {
      if (!live) return
      setHeld(prev => {
        // What came live meanwhile stays after the kept history (for the same profile only).
        const same = prev.id === profileId
        const newer = same ? prev.samples.filter(s => s.at > (kept.at(-1)?.at ?? 0)) : []
        return { id: profileId, samples: [...kept, ...newer], at: same ? prev.at : null, now: prev.now }
      })
    }, () => undefined)
    return () => { live = false }
  }, [profileId])
  const same = held.id === profileId
  const baseSamples = same ? held.samples : []
  if (use && (!same || held.at !== use)) {
    // The moment the reading came (the meter keeps it): rendering stays pure.
    const now = lastUsageAt() || (same ? held.now : 0)
    const samples = withReading(baseSamples, use, now)
    const next = { id: profileId, samples, at: use, now }
    setHeld(next)
    return { samples, now: newest(samples, now) }
  }
  if (!same) {
    const next = { id: profileId, samples: [], at: null, now: lastUsageAt() }
    setHeld(next)
    return { samples: [], now: next.now }
  }
  return { samples: baseSamples, now: newest(baseSamples, held.now) }
}

/** The chart's right edge: the latest moment known (a reading, or the kept history's last). */
function newest(samples: readonly UsageSample[], now: number): number {
  return Math.max(now, samples.at(-1)?.at ?? 0)
}
