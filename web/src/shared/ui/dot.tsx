/* The round shapes of the console (docs/DESIGN.md):
   `rounded-full` lives here and in the scrollbar, nowhere else.

   - `Dot` — a status dot; its colour is its meaning: a `tone` (docs/DESIGN.md
     §13: green works, grey off or not set up, yellow needs attention, red
     broken, the accent «in use now») or a status's `dotClass` passed as
     `className`. A radio mark is two of them.
   - `Avatar` — a round letter or picture for a person or an account.
   - `ProgressBar` — a thin rounded track with a fill; `PROGRESS_TRACK` is the
     track alone, for a bar of several segments. */
import type { ComponentProps, CSSProperties, ReactNode } from 'react'
import { cn } from '~/shared/lib/cn'
import { withHint } from './hint'

const DOT_SIZE = { xs: 'size-1.5', sm: 'size-2', md: 'size-2.5', lg: 'size-4' } as const

export type DotTone = 'ok' | 'off' | 'attention' | 'broken' | 'active'

const DOT_TONE: Record<DotTone, string> = {
  ok: 'bg-success',
  off: 'bg-muted-foreground/50',
  attention: 'bg-warning',
  broken: 'bg-destructive',
  active: 'bg-primary',
}

export function Dot({ size = 'xs', tone, hint, className, ...props }: ComponentProps<'span'> & {
  size?: keyof typeof DOT_SIZE
  tone?: DotTone
  /** What this colour means here and what to do about it; the dot then takes
   *  the pointer a little around itself, so it is easy to hover. */
  hint?: string
}) {
  const dot = (
    <span data-slot="dot" className={cn('inline-block shrink-0 rounded-full', DOT_SIZE[size], tone && DOT_TONE[tone],
      hint && 'relative before:absolute before:-inset-1.5', className)}
      {...props} />
  )
  return withHint(dot, hint)
}

export function Avatar({ className, children, ...props }: ComponentProps<'span'> & { children: ReactNode }) {
  return (
    <span data-slot="avatar"
      className={cn('flex size-7 shrink-0 items-center justify-center rounded-full bg-muted text-xs font-medium text-foreground', className)}
      {...props}>
      {children}
    </span>
  )
}

/** The track of a progress bar: thin, rounded, the muted fill. */
export const PROGRESS_TRACK = 'overflow-hidden rounded-full bg-muted'

export function ProgressBar({ value, label, className, fillClassName = 'bg-primary', style }: {
  /** 0–100. */
  value: number
  /** Without a label the bar is decoration (the number is said in text beside it). */
  label?: string
  className?: string
  fillClassName?: string
  style?: CSSProperties
}) {
  const pct = Math.max(0, Math.min(100, value))
  const fraction = pct / 100
  const a11y = label
    ? { role: 'progressbar', 'aria-label': label, 'aria-valuemin': 0, 'aria-valuemax': 100, 'aria-valuenow': Math.round(pct) }
    : { 'aria-hidden': true }
  return (
    <div data-slot="progress" className={cn('h-1', PROGRESS_TRACK, className)} style={style} {...a11y}>
      <div
        className={cn('h-full w-full origin-left rounded-full transition-transform duration-popup ease-out motion-reduce:transition-none', fillClassName)}
        style={{ transform: `scaleX(${fraction})` }}
      />
    </div>
  )
}
