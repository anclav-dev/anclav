/* Code inside text and a ready command to copy (docs/DESIGN.md §4): one look
   for every place that shows a command, a path or a key name.

   - `InlineCode` — a name inside a sentence, in the mono stack at the size
     of the text around it.
   - `CommandBlock` — a command on its own line, its copy button beside it
     (T3 `CommandBlock`); the caller passes the button. */
import type { ReactNode } from 'react'
import { cn } from '~/shared/lib/cn'

export function InlineCode({ children, className }: { children: ReactNode; className?: string }) {
  return <code className={cn('font-mono text-foreground', className)}>{children}</code>
}

export function CommandBlock({ command, action, className }: { command: string; action?: ReactNode; className?: string }) {
  return (
    <div data-slot="command-block"
      className={cn('flex min-w-0 items-center gap-2 rounded-md border border-border/60 py-1 ps-2 pe-1 font-mono text-xs text-foreground', className)}>
      <span className="min-w-0 flex-1 break-all">{command}</span>
      {action}
    </div>
  )
}
