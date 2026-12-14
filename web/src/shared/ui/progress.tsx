/* A thin progress bar: how far a long task is (`value` from 0 to 1), or that it
   works without a known end (`null`: the bar breathes as a skeleton does). The
   fill moves by transform only (docs/DESIGN.md §11). */
import { cn } from '~/shared/lib/cn'

export function Progress({ value, label, className }: {
  value: number | null
  /** What it is the progress of, for a screen reader. */
  label: string
  className?: string
}) {
  const known = value === null ? null : Math.min(1, Math.max(0, value))
  return (
    <div role="progressbar" aria-label={label} aria-valuemin={0} aria-valuemax={100}
      aria-valuenow={known === null ? undefined : Math.round(known * 100)}
      className={cn('h-1 w-full overflow-hidden rounded-full bg-muted', className)}>
      <div
        className={cn('h-full w-full origin-left rounded-full bg-primary',
          known === null ? 'motion-safe:animate-skeleton' : 'transition-transform duration-popup ease-out')}
        style={known === null ? undefined : { transform: `scaleX(${known})` }} />
    </div>
  )
}
