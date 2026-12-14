/* The rows of a long list of equal rows that are in view of its scroller, so
   a list of hundreds draws a screenful. Kept current from the scroller's own
   scroll and size, never on a timer. */
import { useLayoutEffect, useState } from 'react'

import { observeResize } from './observe-resize'

/** Rows drawn beyond the visible ones each way: a quick scroll shows no gap. */
const OVERSCAN = 6
/** The view's height in rows before the scroller has one (its first frame, a
 *  page without layout). */
const FIRST_VIEW_ROWS = 12

export type VisibleRows = { first: number; last: number }

/** Rows `first` to `last` (exclusive) of `count`, each `rowPx` high. */
export function visibleRows(top: number, height: number, rowPx: number, count: number): VisibleRows {
  const view = height > 0 ? height : FIRST_VIEW_ROWS * rowPx
  const first = Math.max(0, Math.floor(top / rowPx) - OVERSCAN)
  const last = Math.min(count, Math.ceil((top + view) / rowPx) + OVERSCAN)
  return { first, last: Math.max(first, last) }
}

/** The scroll position that brings row `index` into view: unchanged when it is
 *  already; else just far enough, so arrow keys move the view a row at a time. */
export function revealTop(index: number, top: number, height: number, rowPx: number): number {
  const at = index * rowPx
  if (at < top) return at
  if (height > 0 && at + rowPx > top + height) return at + rowPx - height
  return top
}

/** The rows in view of `scroller`, once it exists: the element itself (kept
 *  with a ref callback and `useState`), not a ref object, which is still empty
 *  when a child's first layout effect runs, so the scroll would never be heard. */
export function useVisibleRows(scroller: HTMLElement | null, count: number, rowPx: number): VisibleRows {
  const [view, setView] = useState({ top: 0, height: 0 })
  useLayoutEffect(() => {
    const el = scroller
    if (!el) return
    const read = () => setView({ top: el.scrollTop, height: el.clientHeight })
    read()
    el.addEventListener('scroll', read, { passive: true })
    const unobserve = observeResize(el, read)
    return () => {
      el.removeEventListener('scroll', read)
      unobserve()
    }
  }, [scroller])
  return visibleRows(view.top, view.height, rowPx, count)
}
