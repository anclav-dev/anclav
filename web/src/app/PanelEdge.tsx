/* The inner edge of a side panel (veil's `AppSidebar` `SidebarEdge`): the
   sidebar's right edge, the tools panel's left one. Drag it — wider or
   narrower within the panel's limits, double-click — normal width, arrows —
   16 px at a time. It is the panel's last element: Tab goes through the
   panel in its visual order first. While dragging, only the panel's variable
   on the root changes (`shared/lib/panel-size.ts`); it is remembered on
   release.

   The line lights up on hover, keyboard focus and while dragging — not after
   a click: the press keeps no focus ring (`focus-visible`), so the edge does
   not stay lit once the mouse is released. */
import { useEffect, useRef, useState } from 'react'

import { cn } from '~/shared/lib/cn'
import {
  type PanelSize, SIDEBAR, applyWidth, clampWidth, currentWidth, effectiveSidebarWidth, saveWidth, storedWidth,
} from '~/shared/lib/panel-size'

const STEP = 16

/** `side` — where the panel's edge is: `end` for a panel on the left (its
 *  right edge), `start` for a panel on the right. Moving the edge away from
 *  the panel widens it. */
export function PanelEdge({ panel, side, label, className }: {
  panel: PanelSize
  side: 'start' | 'end'
  label: string
  className?: string
}) {
  const drag = useRef<{ x: number; width: number; last: number } | null>(null)
  const [width, setWidth] = useState(() => storedWidth(panel))
  const clampForPanel = (raw: number) => (
    panel === SIDEBAR && typeof window !== 'undefined'
      ? effectiveSidebarWidth(window.innerWidth, clampWidth(panel, raw))
      : clampWidth(panel, raw)
  )
  useEffect(() => {
    if (panel === SIDEBAR && typeof window !== 'undefined') {
      applyWidth(panel, effectiveSidebarWidth(window.innerWidth, width))
    } else {
      applyWidth(panel, width)
    }
  }, [panel, width])
  const sign = side === 'end' ? 1 : -1
  const finish = () => {
    const d = drag.current
    if (!d) return
    drag.current = null
    document.body.classList.remove('is-resizing')
    const next = clampForPanel(d.last)
    saveWidth(panel, next)
    setWidth(next)
  }
  const step = (by: number) => {
    const next = clampForPanel(currentWidth(panel) + by)
    saveWidth(panel, next)
    setWidth(next)
  }
  return (
    <div role="separator" aria-orientation="vertical" aria-label={label} tabIndex={0}
      aria-valuemin={panel.min} aria-valuemax={panel.max} aria-valuenow={width ?? panel.width}
      className={cn('group/edge absolute inset-y-0 z-sticky flex w-4 cursor-col-resize touch-none justify-center focus-visible:outline-none',
        side === 'end' ? '-right-2' : '-left-2', className)}
      onClick={e => e.stopPropagation()}
      onPointerDown={e => {
        if (e.button !== 0) return
        e.preventDefault()
        const w = currentWidth(panel)
        drag.current = { x: e.clientX, width: w, last: w }
        e.currentTarget.setPointerCapture(e.pointerId)
        document.body.classList.add('is-resizing')
      }}
      onPointerMove={e => {
        const d = drag.current
        if (!d) return
        d.last = clampForPanel(d.width + sign * (e.clientX - d.x))
        applyWidth(panel, d.last)
      }}
      onPointerUp={finish} onPointerCancel={finish} onLostPointerCapture={finish}
      onDoubleClick={() => { saveWidth(panel, null); setWidth(null) }}
      onKeyDown={e => {
        const by = e.key === 'ArrowRight' ? STEP : e.key === 'ArrowLeft' ? -STEP : 0
        if (!by) return
        e.preventDefault()
        step(sign * by)
      }}>
      <span aria-hidden className="h-full w-0.5 bg-transparent transition-colors duration-hover group-hover/edge:bg-foreground/32 group-focus-visible/edge:bg-ring group-active/edge:bg-foreground/50" />
    </div>
  )
}
