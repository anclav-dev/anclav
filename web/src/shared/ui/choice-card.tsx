/* `ChoiceCard`: one of a few options shown as cards, chosen with a click
   (docs/DESIGN.md §1, §6, §8): an executor to start with, what to do with a
   removed project's data, a ready-made action. A bordered box with a title
   and a quiet line under it (or any content); the chosen one carries the
   accent (`primary`, or `destructive` for an option that erases). Hover
   `bg-accent/60`, the shared focus ring, disabled at 64 %.

   The caller gives the meaning: `role="radio"` + `aria-checked` in a
   radio group, `aria-pressed` for a toggle, nothing for a plain action. */
import type { ComponentProps, ReactNode } from 'react'
import { cn } from '~/shared/lib/cn'

export type ChoiceCardTone = 'primary' | 'destructive'
export type ChoiceCardSize = 'default' | 'compact'

const SIZE: Record<ChoiceCardSize, string> = {
  default: 'gap-0.5 rounded-md px-3 py-2 text-sm',
  compact: 'gap-1 rounded-md px-2.5 py-2 text-xs',
}
const CHOSEN: Record<ChoiceCardTone, string> = {
  primary: 'border border-foreground/32',
  destructive: 'border border-destructive/60 bg-destructive/8',
}

export function ChoiceCard({ chosen = false, tone = 'primary', size = 'default', title, description, children, className = '',
  ...button }: Omit<ComponentProps<'button'>, 'title' | 'type'> & {
  chosen?: boolean
  tone?: ChoiceCardTone
  size?: ChoiceCardSize
  /** The option's name, in the foreground colour and medium weight. */
  title?: ReactNode
  /** One quiet line under the name. */
  description?: ReactNode
}) {
  const look = cn(
    'flex min-w-0 cursor-pointer flex-col items-start text-start transition-colors duration-hover ease-out',
    'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring',
    'disabled:cursor-not-allowed disabled:opacity-64',
    SIZE[size],
    chosen ? CHOSEN[tone] : 'stage-panel any-hover:enabled:hover:bg-accent/60',
    className,
  )
  return (
    <button type="button" data-slot="choice-card" className={look} {...button}>
      {title ? <span className="font-medium text-foreground">{title}</span> : null}
      {description ? <span className="text-xs text-muted-foreground">{description}</span> : null}
      {children}
    </button>
  )
}
