/* `FactRow`: one fact of a breakdown as a quiet label and its value
   (docs/DESIGN.md §1, §4): a turn's analysis, what a run saw. Inline — the
   label and a short value on one line, in a wrapping list of facts; `block`
   — the label above a longer value (a task statement, the text that went
   out). `mono` for ids, models and masked text. One look for every
   key/value fact in the console, instead of a layout per card. */
import type { ReactNode } from 'react'
import { cn } from '~/shared/lib/cn'

export function FactRow({ label, mono = false, block = false, className, children }: {
  label: ReactNode
  mono?: boolean
  /** The label above a long value instead of beside it. */
  block?: boolean
  className?: string
  children: ReactNode
}) {
  if (block) {
    return (
      <div data-slot="fact-row" className={cn('flex min-w-0 flex-col gap-1', className)}>
        <span className="text-xs text-muted-foreground">{label}</span>
        <p className={cn('whitespace-pre-wrap text-sm text-foreground/90 [overflow-wrap:anywhere]', mono && 'font-mono text-xs')}>
          {children}
        </p>
      </div>
    )
  }
  return (
    <div data-slot="fact-row" className={cn('flex min-w-0 items-baseline gap-2', className)}>
      <span className="shrink-0 text-xs text-muted-foreground">{label}</span>
      <span className={cn('min-w-0 text-xs font-medium text-foreground/90 [overflow-wrap:anywhere]', mono && 'font-mono')}>
        {children}
      </span>
    </div>
  )
}
