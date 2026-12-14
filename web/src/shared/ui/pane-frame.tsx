/* `PaneFrame`: what a tab of the work area shows (docs/DESIGN.md §17),
   whatever it holds — a terminal, «Files», any kind to come. The tab carries
   its title and cross, its group's toolbar the actions: the pane's own go
   there (`actions`, into `controls.toolbar`), before the group's «+», split
   and «Maximize pane» — once per group, not per pane. The body fills the
   group edge to edge; a press anywhere in it gives its group the keys. */
import type { ReactNode } from 'react'
import { createPortal } from 'react-dom'

/** What the work area gives every pane, the same for each kind. */
export type PaneControls = {
  /** Its group has the keys (⌘W closes this tab). */
  focused: boolean
  onFocus: () => void
  /** Its group's toolbar, where the pane's own actions go. */
  toolbar: HTMLElement | null
}

export function PaneFrame({ title, actions, controls, children }: {
  /** The tab's title, the region's name. */
  title: string
  /** The pane's own actions, in its group's toolbar. */
  actions?: ReactNode
  controls: PaneControls
  children: ReactNode
}) {
  const { focused, onFocus, toolbar } = controls
  return (
    <section aria-label={title} data-pane-focused={focused ? '' : undefined}
      onPointerDownCapture={onFocus} onFocusCapture={onFocus}
      className="flex min-h-0 min-w-0 flex-1 flex-col">
      {actions && toolbar ? createPortal(actions, toolbar) : null}
      {children}
    </section>
  )
}
