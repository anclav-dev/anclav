/* The header of a full view opened inside profile settings (Agent access,
   Connection log, one module): its icon and title on the left, its own
   actions, then «✕» at the far right — it closes the view back to the
   section it came from, and Esc does the same while it is the top panel
   (docs/DESIGN.md §17, «Windows and panels»). */
import { useRef, type ReactNode } from 'react'

import { HeaderControls } from '~/shared/ui/header-controls'
import { usePanelEscape } from '~/shared/ui/panel-escape'

export function SubviewHeader({ icon, title, children, onClose }: {
  icon: ReactNode
  title: string
  /** The view's own actions, before «✕». */
  children?: ReactNode
  onClose: () => void
}) {
  const ref = useRef<HTMLDivElement>(null)
  usePanelEscape(ref, onClose)
  return (
    <div
      ref={ref}
      data-subview-header
      className="flex items-center justify-between gap-3 border-b border-border/60 pb-3"
    >
      <div className="flex min-w-0 items-center gap-2">
        {icon}
        <h2 className="truncate text-sm font-medium text-foreground">{title}</h2>
      </div>
      <HeaderControls className="gap-2" onClose={onClose}>{children}</HeaderControls>
    </div>
  )
}
