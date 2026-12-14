/* The Overview's numbers from what the core sends (`api.overview`): the days
   are local calendar days (days since 1970-01-01 here), a stretch of use still
   open counts up to now. Pure rules, no React. */
import type { ProfileView } from '~/features/profile'
import type { Glance, Overview, ProfileSummary, RefusedCount } from '~/shared/api'
import { locale, num, t } from '~/shared/i18n'
import { agoWords, bytesWord } from '~/shared/profile-words'

/** Decimal units, as `bytesWord` counts. */
const BYTES_PER_KB = 1000
const BYTES_PER_MB = 1_000_000
const DAY_MS = 86_400_000
const MS_PER_S = 1000
const MINUTE_S = 60
const MINUTES_PER_HOUR = 60
/** The days the Overview shows, today last. */
export const WEEK = 7

/** Opens a profile, at one of its views. */
export type Open = (id: string, view?: ProfileView) => void

/** The local calendar day of `d`, as the core numbers days. */
export function dayNumber(d: Date): number {
  return Math.floor(Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()) / DAY_MS)
}

/** The local midnight that starts day `n`, in seconds since the Unix epoch. */
export function dayStart(n: number): number {
  const utc = new Date(n * DAY_MS)
  return new Date(utc.getUTCFullYear(), utc.getUTCMonth(), utc.getUTCDate()).getTime() / MS_PER_S
}

/** The week's day numbers, oldest first, `today` last. */
export function weekDays(today: number): number[] {
  return Array.from({ length: WEEK }, (_, i) => today - WEEK + 1 + i)
}

/** Seconds `g` was in use on day `n`: what its days say, and the part of a
 *  stretch still open that falls on it (`now` in seconds). */
export function activeOn(g: Glance, n: number, now: number): number {
  const kept = g.days.find(d => d.day === n)?.activeS ?? 0
  if (g.busySince === undefined) return kept
  const open = Math.min(now, dayStart(n + 1)) - Math.max(g.busySince, dayStart(n))
  return kept + Math.max(0, open)
}

export type DayBar = { day: number; seconds: number }

export type OverviewStats = {
  /** Seconds in use across the profiles today and over the week. */
  today: number
  week: number
  /** Each day of the week, all profiles together. */
  byDay: DayBar[]
  /** Each profile's week, by its id. */
  weekOf: Record<string, DayBar[]>
  /** The profile in use the longest this week; none when nothing was. */
  mostActive: { id: string; seconds: number } | null
  blockedToday: number
  blockedWeek: number
  /** What refused the most this week, across the profiles; none when nothing was. */
  mostBlocked: RefusedCount | null
  /** Profiles whose last privacy check found this computer. */
  leaks: string[]
  /** Any machine was checked since it started. */
  checked: boolean
  /** Bytes through each profile's exit today, by its id. */
  trafficToday: Record<string, number>
}

const sum = (ns: number[]) => ns.reduce((a, b) => a + b, 0)

function mostBlocked(profiles: Glance[]): RefusedCount | null {
  const by = new Map<string, number>()
  for (const r of profiles.flatMap(g => g.blockedBy)) by.set(r.name, (by.get(r.name) ?? 0) + r.count)
  return [...by].map(([name, count]) => ({ name, count }))
    .sort((a, b) => b.count - a.count || a.name.localeCompare(b.name))[0] ?? null
}

export function overviewStats(o: Overview, today: number, now: number): OverviewStats {
  const days = weekDays(today)
  const weekOf = Object.fromEntries(o.profiles.map(g => [g.id, days.map(day => ({ day, seconds: activeOn(g, day, now) }))]))
  const byDay = days.map((day, i) => ({ day, seconds: sum(o.profiles.map(g => weekOf[g.id][i].seconds)) }))
  const totals = o.profiles.map(g => ({ id: g.id, seconds: sum(weekOf[g.id].map(d => d.seconds)) }))
  const most = totals.reduce<{ id: string; seconds: number } | null>((a, b) => (b.seconds > (a?.seconds ?? 0) ? b : a), null)
  const on = (g: Glance, day: number) => g.days.find(d => d.day === day)
  return {
    today: byDay[WEEK - 1].seconds,
    week: sum(byDay.map(d => d.seconds)),
    byDay,
    weekOf,
    mostActive: most,
    blockedToday: sum(o.profiles.map(g => on(g, today)?.blocked ?? 0)),
    blockedWeek: sum(o.profiles.flatMap(g => g.days.filter(d => d.day >= days[0]).map(d => d.blocked))),
    mostBlocked: mostBlocked(o.profiles),
    leaks: o.profiles.filter(g => g.leak).map(g => g.id),
    checked: o.profiles.some(g => g.checked),
    trafficToday: Object.fromEntries(o.profiles.map(g => {
      const d = on(g, today)
      return [g.id, d ? d.sent + d.received : 0]
    })),
  }
}

/** What a machine needs, each a line under its row with its one action: a
 *  restart onto the current image, harness updates, a start after it stopped
 *  while unused, an exit that does not connect, a privacy check that found
 *  this computer. */
export type MachineNote =
  | { kind: 'behind' }
  | { kind: 'updates'; count: number }
  | { kind: 'stoppedIdle' }
  | { kind: 'exitDown'; why: string }
  | { kind: 'leak' }

export function machineNotes(p: ProfileSummary, g: Glance | undefined): MachineNote[] {
  const running = p.state === 'running'
  const notes: MachineNote[] = []
  if (running && p.imageOlder) notes.push({ kind: 'behind' })
  if (p.agentsEnabled !== false && g && g.updates > 0) notes.push({ kind: 'updates', count: g.updates })
  if (p.state === 'stopped' && p.stoppedIdle) notes.push({ kind: 'stoppedIdle' })
  if (running && p.exitDown) notes.push({ kind: 'exitDown', why: p.exitDown })
  if (g?.leak) notes.push({ kind: 'leak' })
  return notes
}

/** The profiles by when they were last in use: in use now first, then running,
 *  then by the end of their last use; never used last, in their own order. */
export function byRecentUse(profiles: ProfileSummary[], o: Overview): ProfileSummary[] {
  const rank = (p: ProfileSummary) => {
    const g = o.profiles.find(x => x.id === p.id)
    if (g?.busySince !== undefined) return Number.MAX_SAFE_INTEGER
    if (p.state === 'running') return Number.MAX_SAFE_INTEGER - 1
    return g?.lastUsed ?? -1
  }
  return profiles.map(p => ({ p, at: rank(p) })).sort((a, b) => b.at - a.at).map(x => x.p)
}

export type MachineSort = 'activity' | 'name' | 'running'

export const MACHINE_SORTS: readonly MachineSort[] = ['activity', 'name', 'running']

export function isMachineSort(value: unknown): value is MachineSort {
  return value === 'activity' || value === 'name' || value === 'running'
}

const STATE_ORDER: Record<ProfileSummary['state'], number> = {
  running: 0,
  starting: 1,
  stopping: 2,
  failed: 3,
  stopped: 4,
}

/** Orders the Overview's machines by the chosen sort mode. */
export function sortMachines(profiles: ProfileSummary[], o: Overview | null, sort: MachineSort): ProfileSummary[] {
  const byName = (a: ProfileSummary, b: ProfileSummary) => a.name.localeCompare(b.name, locale(), { sensitivity: 'base' })
  if (sort === 'name') return [...profiles].sort(byName)
  if (sort === 'running') {
    return [...profiles].sort((a, b) => STATE_ORDER[a.state] - STATE_ORDER[b.state] || byName(a, b))
  }
  return o ? byRecentUse(profiles, o) : [...profiles]
}

/** A time in use: «0 min», «45 min», «3 h 20 min». */
export function durationWords(seconds: number): string {
  const minutes = Math.floor(Math.max(0, seconds) / MINUTE_S)
  const hours = Math.floor(minutes / MINUTES_PER_HOUR)
  return hours > 0
    ? t('{h} h {m} min', { h: hours, m: minutes % MINUTES_PER_HOUR })
    : t('{m} min', { m: minutes })
}

/** Bytes through an exit: «12 KB» below a megabyte, then as sizes are said. */
export function trafficWords(bytes: number): string {
  return bytes < BYTES_PER_MB ? t('{n} KB', { n: num(bytes / BYTES_PER_KB, 0) }) : bytesWord(bytes)
}

/** «In use now», «2 h ago» or «Not used yet». */
export function lastActiveWords(g: Glance | undefined, now: number): string {
  if (g?.busySince !== undefined) return t('In use now')
  return g?.lastUsed === undefined ? t('Not used yet') : agoWords(g.lastUsed, now)
}
