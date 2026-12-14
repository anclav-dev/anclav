/* A block card on the page and its header.

   The surface matches `SettingsGroup`: radius 12 (`rounded-2xl`), transparent
   canvas with a quiet 1 px `stage-panel` outline, no shadow (docs/DESIGN.md).
   The heading is `text-sm font-medium` and stands inside the card: an overline,
   the heading, a strip of facts and actions on the right. */
import type { ComponentProps, ReactNode } from 'react'

import { cn } from '~/shared/lib/cn'

/** `flush` (Anclav): a card of rows that span it edge to edge
 *  (docs/DESIGN.md §13); it pads nothing itself. */
export function Panel({ className, flush = false, ...props }: ComponentProps<'section'> & { flush?: boolean }) {
  return (
    <section
      data-slot="panel"
      className={cn('min-w-0 rounded-2xl stage-panel text-foreground', flush ? 'overflow-hidden' : 'p-4', className)}
      {...props}
    />
  )
}

export function PanelHeader({ eyebrow, icon, title, hint, actions, className }: {
  eyebrow?: ReactNode
  /** Anclav: a 16 px icon before the heading, plain colour (docs/DESIGN.md §7). */
  icon?: ReactNode
  title?: ReactNode
  /** The line under the heading: an explanation or a strip of facts
   *  separated by «·». */
  hint?: ReactNode
  actions?: ReactNode
  className?: string
}) {
  return (
    <div className={cn('mb-3 flex flex-wrap items-start justify-between gap-x-4 gap-y-2', className)}>
      <div className="min-w-0 flex-1 basis-64">
        {eyebrow ? <p className="mb-0.5 text-xs text-muted-foreground">{eyebrow}</p> : null}
        {title ? (
          <h2 className="flex min-h-6 items-center gap-2 text-sm font-medium text-foreground [&>svg]:size-4 [&>svg]:shrink-0 [&>svg]:text-muted-foreground">
            {icon}
            {title}
          </h2>
        ) : null}
        {/* `div`, not `p`: the hint sometimes contains a status line. */}
        {hint ? <div className="mt-0.5 text-xs text-muted-foreground">{hint}</div> : null}
      </div>
      {actions ? <div className="flex flex-wrap items-center gap-1.5">{actions}</div> : null}
    </div>
  )
}
