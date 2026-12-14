/* A small live chart in the style of the Overview's day bars (`DayBars`,
   docs/DESIGN.md §14): one series, a bar per sample on a fixed scale
   (a share of the most it can be, so the bars never jump with a rescale),
   the newest in the accent, the rest in muted-foreground, a slot not
   filled yet a hairline on the baseline. Each bar keeps its sample's number
   as its key and slides one slot left as the next comes, so the chart moves
   smoothly instead of redrawing. Nothing to hover; the whole chart is said
   in words for a screen reader. */
import { cn } from '~/shared/lib/cn'

/** One sample: its number (rising) and its share, 0..1. */
export type LiveBar = { seq: number; share: number }

const GEOMETRY = {
  sm: { bar: 2, gap: 1, height: 16, box: 'h-4 w-16' },
  md: { bar: 4, gap: 2, height: 56, box: 'h-14 w-full' },
} as const
/** A sample of nothing still shows as a hairline. */
const FLOOR = 1

/** `bars` oldest first, at most `slots` of them, the newest at the right. */
export function LiveBars({ bars, slots, label, size = 'md', className }: {
  bars: LiveBar[]
  slots: number
  label: string
  size?: keyof typeof GEOMETRY
  className?: string
}) {
  const g = GEOMETRY[size]
  const step = g.bar + g.gap
  const width = slots * step - g.gap
  const shown = bars.slice(-slots)
  const first = slots - shown.length
  const last = shown.length - 1
  return (
    <figure role="img" aria-label={label} className={cn('min-w-0', className)}>
      <svg aria-hidden viewBox={`0 0 ${width} ${g.height}`} preserveAspectRatio="none" className={cn('block', g.box)}>
        <rect x={0} y={g.height - FLOOR} width={width} height={FLOOR} className="fill-border" />
        {shown.map((b, i) => {
          const h = Math.max(FLOOR, Math.min(1, Math.max(0, b.share)) * g.height)
          return (
            <rect key={b.seq} x={0} y={g.height - h} width={g.bar} height={h} rx={h > 2 ? 0.5 : 0}
              style={{ transform: `translateX(${(first + i) * step}px)` }}
              className={cn('transition-[fill,opacity,transform] duration-surface ease-in-out starting:opacity-0 motion-reduce:transition-none',
                i === last ? 'fill-primary' : 'fill-muted-foreground/50')} />
          )
        })}
      </svg>
    </figure>
  )
}
