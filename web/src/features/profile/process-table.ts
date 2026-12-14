/* The «Processes» list as plain data: which rows a search keeps, their
   order by a column, and the numbers as words. CPU is ordered by whole
   percent, so rows whose use differs by a hair do not trade places every
   second; ties keep the pid's order. */
import type { ProcessRow, ProcessSample } from '~/shared/api'
import { t } from '~/shared/i18n'
import { bytesWord } from '~/shared/profile-words'

export type SortKey = 'name' | 'user' | 'cpu' | 'memory' | 'up' | 'pid'
export type Sort = { key: SortKey; direction: 'asc' | 'desc' }

export const DEFAULT_SORT: Sort = { key: 'cpu', direction: 'desc' }

/** One core busy all the time, in a sample's CPU unit. */
export const ONE_CORE = 1000
const PERCENT = 100
/** CPU is compared by this step (one percent of a core). */
const CPU_STEP = ONE_CORE / PERCENT

const TEXT_KEYS: ReadonlySet<SortKey> = new Set(['name', 'user'])

/** The same column turns the order around; another starts with its natural
 *  one: names A to Z, numbers largest first. */
export function nextSort(sort: Sort, key: SortKey): Sort {
  if (sort.key === key) return { key, direction: sort.direction === 'asc' ? 'desc' : 'asc' }
  return { key, direction: TEXT_KEYS.has(key) ? 'asc' : 'desc' }
}

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' })

function compare(a: ProcessRow, b: ProcessRow, key: SortKey): number {
  switch (key) {
    case 'name': return collator.compare(a.name, b.name)
    case 'user': return collator.compare(a.user, b.user)
    case 'cpu': return Math.round(a.cpu / CPU_STEP) - Math.round(b.cpu / CPU_STEP)
    case 'memory': return a.memory - b.memory
    case 'up': return a.up - b.up
    case 'pid': return a.pid - b.pid
  }
}

/** Whether `row` matches every word of `query`: in its name, arguments,
 *  user or pid. */
function matches(row: ProcessRow, words: string[]): boolean {
  const hay = `${row.name} ${row.args} ${row.user} ${row.pid}`.toLocaleLowerCase()
  return words.every(w => hay.includes(w))
}

export function shownRows(rows: readonly ProcessRow[], query: string, sort: Sort): ProcessRow[] {
  const words = query.toLocaleLowerCase().split(/\s+/).filter(Boolean)
  const sign = sort.direction === 'asc' ? 1 : -1
  return rows
    .filter(r => words.length === 0 || matches(r, words))
    .sort((a, b) => sign * compare(a, b, sort.key) || a.pid - b.pid)
}

const numberFormat = new Intl.NumberFormat(undefined, { maximumFractionDigits: 1, minimumFractionDigits: 1 })

/** A share of one core as a percent with one decimal: «0.0 %», «182.4 %». */
export function cpuWord(milli: number): string {
  return t('{n} %', { n: numberFormat.format(milli / CPU_STEP) })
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

export const memoryWord = bytesWord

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
