/* The «Processes» list as plain data: which rows a search keeps, the
   numbers as words, and the rows kept in place under the pointer. Their
   order by a column is `process-layout.ts`. */
import type { ProcessRow, ProcessSample } from '~/shared/api'
import { t } from '~/shared/i18n'
import { fixedNumber } from '~/shared/format'

/** One core busy all the time, in a sample's CPU unit. */
export const ONE_CORE = 1000
const PERCENT = 100
/** CPU is compared by this step (one percent of a core). */
export const CPU_STEP = ONE_CORE / PERCENT

/** Whether `row` matches every word of `query`: in its name, arguments,
 *  user or pid. */
function matches(row: ProcessRow, words: string[]): boolean {
  const hay = `${row.name} ${row.args} ${row.user} ${row.pid}`.toLocaleLowerCase()
  return words.every(w => hay.includes(w))
}

/** The rows a search keeps, in their order. */
export function searched(rows: readonly ProcessRow[], query: string): ProcessRow[] {
  const words = query.toLocaleLowerCase().split(/\s+/).filter(Boolean)
  return words.length === 0 ? rows.slice() : rows.filter(r => matches(r, words))
}

/** A share of one core as a percent with one decimal: «0.0 %», «182.4 %». */
export function cpuWord(milli: number): string {
  return t('{n} %', { n: fixedNumber(milli / CPU_STEP, 1) })
}

/** The whole machine's CPU as a percent of all its cores, whole. */
export function machineCpuShare(s: ProcessSample): number {
  return s.cpu / (Math.max(1, s.cores) * ONE_CORE)
}

export function memoryShare(s: ProcessSample): number {
  return s.memoryTotal > 0 ? s.memoryUsed / s.memoryTotal : 0
}

export function percentWord(share: number): string {
  return t('{n} %', { n: Math.round(share * PERCENT) })
}

const MINUTE_S = 60
const HOUR_M = 60
const DAY_H = 24

/** How long a process has run, short: «45 s», «12 min», «3 h 05», «2 d 4 h». */
export function upWord(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds))
  if (s < MINUTE_S) return t('{n} s', { n: s })
  const m = Math.floor(s / MINUTE_S)
  if (m < HOUR_M) return t('{m} min', { m })
  const h = Math.floor(m / HOUR_M)
  if (h < DAY_H) return t('{h} h {mm}', { h, mm: String(m % HOUR_M).padStart(2, '0') })
  return t('{d} d {h} h', { d: Math.floor(h / DAY_H), h: h % DAY_H })
}

/** The process using most of `pick`, if any uses some. */
export function busiest(rows: readonly ProcessRow[], pick: (r: ProcessRow) => number): ProcessRow | null {
  let top: ProcessRow | null = null
  for (const r of rows) if (pick(r) > 0 && (!top || pick(r) > pick(top))) top = r
  return top
}

/** `rows` in the order of `pids` (the order the person had under the
 *  pointer), the ones new since at the end: rows do not move while the
 *  pointer is over the list. Without `pids`, as they are. */
export function keepOrder(rows: readonly ProcessRow[], pids: readonly number[] | null): ProcessRow[] {
  if (!pids) return rows.slice()
  const at = new Map(pids.map((pid, i) => [pid, i]))
  const last = pids.length
  return rows.slice().sort((a, b) => (at.get(a.pid) ?? last) - (at.get(b.pid) ?? last))
}
