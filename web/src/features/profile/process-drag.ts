/* Where a column heading dragged along the heading row lands, as plain data:
   before the first heading whose middle is right of the pointer, or at the
   end; the name stays first, so nothing lands before it. */
import type { ColumnKey } from './process-columns'

export type HeadCell = { key: ColumnKey; left: number; right: number }

/** The heading `key` lands before (`null`: at the end) and the x of the line
 *  that shows it, for a pointer at `x`. */
export function dropAt(cells: readonly HeadCell[], dragged: ColumnKey, x: number): { before: ColumnKey | null; line: number } {
  const others = cells.filter(c => c.key !== dragged && c.key !== 'name')
  for (const c of others) {
    if (x < (c.left + c.right) / 2) return { before: c.key, line: c.left }
  }
  const last = cells.at(-1)
  return { before: null, line: last ? last.right : 0 }
}

/** Whether a drop changes the order: not onto its own place. */
export function movesSomething(order: readonly ColumnKey[], dragged: ColumnKey, before: ColumnKey | null): boolean {
  const at = order.indexOf(dragged)
  const next = before === null ? null : order.indexOf(before)
  if (next === null) return at !== order.length - 1
  return next !== at && next !== at + 1
}

/** A press that moved less than this is a click (it sorts), not a drag. */
export const DRAG_SLOP = 4
