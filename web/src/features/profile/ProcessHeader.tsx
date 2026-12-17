/* The process list's heading row, as in Activity Monitor: a click on a
   heading sorts by it (again: the other way), a heading dragged left or right
   moves its column (a line in the accent shows where it lands; the name stays
   first), a heading's right edge dragged makes its column wider or narrower
   (double-click: its first width; arrows: 16 px), and a right-click opens the
   view menu (`process-menu.ts`). The edges carry no hover hint. */
import { useRef, useState, type PointerEvent as ReactPointerEvent } from 'react'
import { GripVerticalIcon } from 'lucide-react'

import { cn } from '~/shared/lib/cn'
import type { MenuEntry } from '~/shared/lib/context-menu'
import { t } from '~/shared/i18n'
import { useContextItems } from '~/shared/ui/context-menu'
import { SortHead } from '~/shared/ui/sort-head'

import { COLUMNS, type ColumnKey } from './process-columns'
import { DRAG_SLOP, dropAt, movesSomething, type HeadCell } from './process-drag'
import { MAX_WIDTH, MIN_WIDTH, clampWidth, type Sort } from './process-layout'

const KEY_STEP = 16

type Dragging = { key: ColumnKey; x: number; before: ColumnKey | null; line: number }

export function ProcessHeader({ columns, grid, sort, widthOf, onSort, onMove, onResize, menu }: {
  columns: ColumnKey[]
  /** The row's `grid-template-columns`, shared with the rows. */
  grid: string
  sort: Sort
  /** A column's width set now; `null` while it takes the room left. */
  widthOf: (key: ColumnKey) => number | null
  onSort: (key: ColumnKey) => void
  onMove: (key: ColumnKey, before: ColumnKey | null) => void
  /** A width in pixels while dragging (`done` at its end, or a key or a
   *  double-click); `null`: back to the first. */
  onResize: (key: ColumnKey, px: number | null, done: boolean) => void
  /** The view menu, with the moves of the heading `at` (under the pointer). */
  menu: (at: ColumnKey | null) => MenuEntry[]
}) {
  const row = useRef<HTMLDivElement>(null)
  const [dragging, setDragging] = useState<Dragging | null>(null)
  // The click that ends a drag does not sort.
  const justDragged = useRef(false)
  useContextItems(row, e => {
    const at = (e.target as Element | null)?.closest<HTMLElement>('[data-col]')?.dataset.col as ColumnKey | undefined
    return menu(at ?? null)
  })

  const cells = (): HeadCell[] => {
    const box = row.current?.getBoundingClientRect()
    const heads = row.current?.querySelectorAll<HTMLElement>('[data-col]') ?? []
    return [...heads].map(h => {
      const r = h.getBoundingClientRect()
      return { key: h.dataset.col as ColumnKey, left: r.left - (box?.left ?? 0), right: r.right - (box?.left ?? 0) }
    })
  }

  const startDrag = (key: ColumnKey, e: ReactPointerEvent<HTMLDivElement>) => {
    if (e.button !== 0 || key === 'name' || (e.target as Element).closest('[data-col-edge]')) return
    const startX = e.clientX
    const cell = e.currentTarget
    const pointer = e.pointerId
    let moved: Dragging | null = null
    const move = (ev: PointerEvent) => {
      if (ev.buttons === 0) { end(); return }
      if (!moved && Math.abs(ev.clientX - startX) < DRAG_SLOP) return
      // A drag now (not a click): captured, so its release comes back even
      // from outside the window.
      if (!moved && !cell.hasPointerCapture(pointer)) cell.setPointerCapture(pointer)
      const x = ev.clientX - (row.current?.getBoundingClientRect().left ?? 0)
      const at = dropAt(cells(), key, x)
      moved = { key, x, ...at }
      setDragging(moved)
    }
    const end = () => {
      window.removeEventListener('pointermove', move)
      window.removeEventListener('pointerup', end)
      window.removeEventListener('pointercancel', end)
      cell.removeEventListener('lostpointercapture', end)
      setDragging(null)
      if (!moved) return
      justDragged.current = true
      setTimeout(() => { justDragged.current = false }, 0)
      if (movesSomething(columns, moved.key, moved.before)) onMove(moved.key, moved.before)
      moved = null
    }
    window.addEventListener('pointermove', move)
    window.addEventListener('pointerup', end)
    window.addEventListener('pointercancel', end)
    cell.addEventListener('lostpointercapture', end)
  }

  return (
    <div ref={row} role="row" style={{ gridTemplateColumns: grid }}
      className="relative grid h-8 items-center gap-x-3 border-y border-border/60 px-4 select-none">
      {columns.map(key => {
        const c = COLUMNS[key]
        return (
          <div key={key} data-col={key} role="presentation" onPointerDown={e => startDrag(key, e)}
            className={cn('relative flex h-full min-w-0 items-center', c.end && 'justify-end',
              dragging?.key === key && 'opacity-40', key !== 'name' && 'cursor-grab')}>
            <SortHead label={c.label} hint={c.hint} active={sort.key === key} direction={sort.direction}
              align={c.end ? 'end' : 'start'} onSort={() => { if (!justDragged.current) onSort(key) }} />
            <ColumnEdge label={t('Width of «{name}»', { name: c.label })}
              now={widthOf(key)}
              width={() => row.current?.querySelector<HTMLElement>(`[data-col="${key}"]`)?.offsetWidth ?? c.width}
              onResize={(px, done) => onResize(key, px, done)} />
          </div>
        )
      })}
      <span role="columnheader" aria-label={t('Actions')} />
      {dragging ? <DragMarks dragging={dragging} /> : null}
    </div>
  )
}

function DragMarks({ dragging }: { dragging: Dragging }) {
  return (
    <>
      <span aria-hidden className="pointer-events-none absolute inset-y-1 z-raised w-0.5 -translate-x-1/2 bg-primary"
        style={{ left: dragging.line }} />
      <span aria-hidden style={{ left: dragging.x }}
        className="popup-surface pointer-events-none absolute top-1 z-raised flex h-6 -translate-x-1/2 items-center gap-1 rounded-sm px-2 text-xs font-medium whitespace-nowrap text-foreground">
        <GripVerticalIcon className="size-3 text-muted-foreground" />
        {COLUMNS[dragging.key].label}
      </span>
    </>
  )
}

/** A heading's right edge: drag it to make the column wider or narrower. */
function ColumnEdge({ label, now, width, onResize }: {
  label: string
  /** Its width as set (for a screen reader); `null` while it takes the room left. */
  now: number | null
  /** The column's width as drawn, in pixels. */
  width: () => number
  onResize: (px: number | null, done: boolean) => void
}) {
  const drag = useRef<{ x: number; width: number; last: number | null } | null>(null)
  const finish = () => {
    const d = drag.current
    if (!d) return
    drag.current = null
    document.body.classList.remove('is-resizing')
    if (d.last !== null) onResize(d.last, true)
  }
  return (
    <div role="separator" aria-orientation="vertical" aria-label={label} tabIndex={0} data-col-edge=""
      aria-valuemin={MIN_WIDTH} aria-valuemax={MAX_WIDTH} aria-valuenow={now ?? undefined}
      className="group/edge absolute inset-y-0 -right-2 z-raised flex w-3 cursor-col-resize touch-none justify-center focus-visible:outline-none"
      onClick={e => e.stopPropagation()}
      onPointerDown={e => {
        if (e.button !== 0) return
        e.preventDefault()
        e.stopPropagation()
        drag.current = { x: e.clientX, width: width(), last: null }
        e.currentTarget.setPointerCapture(e.pointerId)
        document.body.classList.add('is-resizing')
      }}
      onPointerMove={e => {
        const d = drag.current
        if (!d) return
        d.last = clampWidth(d.width + e.clientX - d.x)
        onResize(d.last, false)
      }}
      onPointerUp={finish} onPointerCancel={finish} onLostPointerCapture={finish}
      onDoubleClick={() => onResize(null, true)}
      onKeyDown={e => {
        const by = e.key === 'ArrowRight' ? KEY_STEP : e.key === 'ArrowLeft' ? -KEY_STEP : 0
        if (!by) return
        e.preventDefault()
        onResize(clampWidth(width() + by), true)
      }}>
      <span aria-hidden className="h-full w-0.5 bg-transparent transition-colors duration-hover group-hover/edge:bg-foreground/32 group-focus-visible/edge:bg-ring group-active/edge:bg-foreground/50" />
    </div>
  )
}
