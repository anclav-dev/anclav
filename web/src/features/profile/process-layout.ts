/* The person's own arrangement of each process view, as plain data: which
   columns show, in which order, how wide, and what sorts the list; and
   whether the charts show, per profile in the app and in the window. Kept
   in the page's storage (`shared/storage.ts`); what is read back is checked,
   so a stored layout from another version never breaks the list. */
import type { ProcessDetail, ProcessRow } from '~/shared/api'
import { STORAGE_KEYS, readStored, writeStored, writeStoredJson, type StorageLike } from '~/shared/storage'

import { COLUMNS, PROCESS_TABS, TAB_COLUMNS, type ColumnKey, type ProcessTab } from './process-columns'
import { CPU_STEP } from './process-table'

export type SortDirection = 'asc' | 'desc'
export type Sort = { key: ColumnKey; direction: SortDirection }

export type TabLayout = {
  /** Every column the view offers, in the order they stand. */
  order: ColumnKey[]
  hidden: ColumnKey[]
  /** Widths the person set, in pixels; the others keep their first one. */
  widths: Partial<Record<ColumnKey, number>>
  sort: Sort
}

export type Layouts = Record<ProcessTab, TabLayout>

/** A column is never narrower than this, nor wider than `MAX_WIDTH`. */
export const MIN_WIDTH = 48
export const MAX_WIDTH = 640

const TEXT_KEYS: ReadonlySet<ColumnKey> = new Set(['name', 'user'])

export function defaultLayout(tab: ProcessTab): TabLayout {
  const { shown, hidden, sort } = TAB_COLUMNS[tab]
  return { order: [...shown, ...hidden], hidden: [...hidden], widths: {}, sort: { key: sort, direction: 'desc' } }
}

export function defaultLayouts(): Layouts {
  return { cpu: defaultLayout('cpu'), memory: defaultLayout('memory'), disk: defaultLayout('disk'), network: defaultLayout('network') }
}

/** The same column turns the order around; another starts with its natural
 *  one: names A to Z, numbers largest first. */
export function nextSort(sort: Sort, key: ColumnKey): Sort {
  if (sort.key === key) return { key, direction: sort.direction === 'asc' ? 'desc' : 'asc' }
  return { key, direction: TEXT_KEYS.has(key) ? 'asc' : 'desc' }
}

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' })

/** How two rows stand by a column: CPU by whole percent, so rows whose use
 *  differs by a hair do not trade places every second; numbers not read go
 *  last whichever way the list runs. */
function compareBy(a: ProcessRow, b: ProcessRow, sort: Sort): number {
  const sign = sort.direction === 'asc' ? 1 : -1
  if (sort.key === 'cpu') return sign * (Math.round(a.cpu / CPU_STEP) - Math.round(b.cpu / CPU_STEP))
  const va = COLUMNS[sort.key].value(a)
  const vb = COLUMNS[sort.key].value(b)
  if (va === null || vb === null) return va === vb ? 0 : va === null ? 1 : -1
  if (typeof va === 'string' || typeof vb === 'string') return sign * collator.compare(String(va), String(vb))
  return sign * (va - vb)
}

/** `rows` in the order of `sort`; ties keep the pid's order. */
export function sortedRows(rows: readonly ProcessRow[], sort: Sort): ProcessRow[] {
  return rows.slice().sort((a, b) => compareBy(a, b, sort) || a.pid - b.pid)
}

/** Shows or hides a column; the name always shows. */
export function toggleColumn(layout: TabLayout, key: ColumnKey): TabLayout {
  if (key === 'name') return layout
  const hidden = layout.hidden.includes(key) ? layout.hidden.filter(k => k !== key) : [...layout.hidden, key]
  return { ...layout, hidden }
}

/** Puts `key` just before `before` (`null`: at the end); the name stays first. */
export function moveColumn(layout: TabLayout, key: ColumnKey, before: ColumnKey | null): TabLayout {
  if (key === 'name' || key === before) return layout
  const rest = layout.order.filter(k => k !== key)
  const found = before === null ? rest.length : rest.indexOf(before)
  if (found < 0) return layout
  const at = Math.max(1, found)
  const order = [...rest.slice(0, at), key, ...rest.slice(at)]
  return { ...layout, order }
}

export function clampWidth(px: number): number {
  return Math.round(Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, px)))
}

/** Sets a column's width; `null`: back to its first width. */
export function resizeColumn(layout: TabLayout, key: ColumnKey, px: number | null): TabLayout {
  const widths = { ...layout.widths }
  if (px === null) delete widths[key]
  else widths[key] = clampWidth(px)
  return { ...layout, widths }
}

/** The width a column has now; `null` for the name while it takes the room left. */
export function widthOf(layout: TabLayout, key: ColumnKey): number | null {
  return layout.widths[key] ?? (key === 'name' ? null : COLUMNS[key].width)
}

/** The columns shown, in order, that the machine can give. */
export function shownColumns(layout: TabLayout, available: (key: ColumnKey) => boolean): ColumnKey[] {
  return layout.order.filter(k => !layout.hidden.includes(k) && available(k))
}

/** A stored layout made whole and safe: unknown columns dropped, missing
 *  ones added hidden at the end, the name first, widths in range. */
export function checkedLayout(tab: ProcessTab, stored: unknown): TabLayout {
  const base = defaultLayout(tab)
  if (!stored || typeof stored !== 'object') return base
  const s = stored as Partial<Record<keyof TabLayout, unknown>>
  const offered = new Set(base.order)
  const isKey = (k: unknown): k is ColumnKey => typeof k === 'string' && offered.has(k as ColumnKey)
  const listed = Array.isArray(s.order) ? s.order.filter(isKey) : []
  const order: ColumnKey[] = ['name', ...new Set(listed.filter(k => k !== 'name'))]
  const missing = base.order.filter(k => !order.includes(k))
  const hidden = Array.isArray(s.hidden) ? s.hidden.filter(isKey).filter(k => k !== 'name') : base.hidden
  const widths: Partial<Record<ColumnKey, number>> = {}
  if (s.widths && typeof s.widths === 'object') {
    for (const [k, v] of Object.entries(s.widths)) if (isKey(k) && typeof v === 'number' && Number.isFinite(v)) widths[k] = clampWidth(v)
  }
  const sort = s.sort as Partial<Sort> | undefined
  const sortOk = sort && isKey(sort.key) && (sort.direction === 'asc' || sort.direction === 'desc')
  return {
    order: [...order, ...missing],
    hidden: [...new Set([...hidden, ...missing.filter(k => base.hidden.includes(k))])],
    widths,
    sort: sortOk ? { key: sort.key as ColumnKey, direction: sort.direction as SortDirection } : base.sort,
  }
}

export function readLayouts(store?: StorageLike | null): Layouts {
  let stored: unknown = null
  try {
    stored = JSON.parse(readStored(STORAGE_KEYS.processColumns, store) ?? 'null')
  } catch {
    // Not JSON: the first layouts.
  }
  const all = (stored && typeof stored === 'object' ? stored : {}) as Partial<Record<ProcessTab, unknown>>
  const layouts = defaultLayouts()
  for (const tab of PROCESS_TABS) layouts[tab] = checkedLayout(tab, all[tab])
  return layouts
}

export function writeLayouts(layouts: Layouts, store?: StorageLike | null): void {
  writeStoredJson(STORAGE_KEYS.processColumns, layouts, store)
}

/** Writes one view's layout into what is stored, the others as they are
 *  there (another page may have changed them). */
export function writeLayout(view: ProcessTab, layout: TabLayout, store?: StorageLike | null): void {
  writeLayouts({ ...readLayouts(store), [view]: layout }, store)
}

/** The views whose costlier numbers `layout` needs: only those of the
 *  columns it shows (a CPU view with «Wakeups» hidden reads no threads). */
export function detailsOf(layout: TabLayout): ProcessDetail[] {
  const shown = layout.order.filter(k => !layout.hidden.includes(k))
  return [...new Set(shown.flatMap(k => COLUMNS[k].detail ?? []))]
}

/** Where a process monitor is shown: the profile's page or its own window. */
export type MonitorPlace = 'panel' | 'window'

const chartsKey = (place: MonitorPlace, profile: string) => `${place}:${profile}`

/** Whether the charts show at `place` for `profile` (they do unless hidden). */
export function readChartsShown(place: MonitorPlace, profile: string, store?: StorageLike | null): boolean {
  try {
    const hidden: unknown = JSON.parse(readStored(STORAGE_KEYS.processChartsHidden, store) ?? '[]')
    return !(Array.isArray(hidden) && hidden.includes(chartsKey(place, profile)))
  } catch {
    // Not JSON: shown.
    return true
  }
}

export function writeChartsShown(place: MonitorPlace, profile: string, shown: boolean, store?: StorageLike | null): void {
  let hidden: string[] = []
  try {
    const stored: unknown = JSON.parse(readStored(STORAGE_KEYS.processChartsHidden, store) ?? '[]')
    if (Array.isArray(stored)) hidden = stored.filter((k): k is string => typeof k === 'string')
  } catch {
    // Not JSON: start over.
  }
  const key = chartsKey(place, profile)
  const next = shown ? hidden.filter(k => k !== key) : [...new Set([...hidden, key])]
  writeStoredJson(STORAGE_KEYS.processChartsHidden, next, store)
}

/** The view last shown, the same for the app and the windows. */
export function readTab(store?: StorageLike | null): ProcessTab {
  const tab = readStored(STORAGE_KEYS.processTab, store)
  return PROCESS_TABS.find(t => t === tab) ?? 'cpu'
}

export function writeTab(tab: ProcessTab, store?: StorageLike | null): void {
  writeStored(STORAGE_KEYS.processTab, tab, store)
}

/** The name column, while it takes the room left, is never narrower. */
export const NAME_MIN = 160
/** The row's end: its «End process» button. */
const ACTION_COLUMN = '1.5rem'
const GAP_PX = 12
const ACTION_PX = 24
const SIDES_PX = 32

/** The least width the list keeps before it scrolls sideways: every column
 *  at its width, the name at its least. */
export function minWidthOf(columns: readonly ColumnKey[], layout: TabLayout): number {
  const widths = columns.reduce((sum, key) => sum + (widthOf(layout, key) ?? NAME_MIN), 0)
  return widths + columns.length * GAP_PX + ACTION_PX + SIDES_PX
}

/** The `grid-template-columns` of the heading and the rows. */
export function gridOf(columns: readonly ColumnKey[], layout: TabLayout): string {
  const parts = columns.map(key => {
    const w = widthOf(layout, key)
    return w === null ? `minmax(${NAME_MIN}px,1fr)` : `${w}px`
  })
  return [...parts, ACTION_COLUMN].join(' ')
}
