/* The one chart of a number over time (docs/DESIGN.md §14): a thin bar per
   column across the span it shows — the last 5 minutes by default — on a
   fixed scale (a share of the most it can be), the newest column in the
   accent, the rest in muted-foreground, an empty column a hairline on the
   baseline. Its samples come from the app's own history (the machine's use
   is kept for 15 minutes outside the page, `api.usageHistory`), so it shows
   the past minutes the moment it opens, and moves on with each new reading.
   Nothing to hover; the whole chart is said in words for a screen reader.

       <TimeChart points={[{ at, value }]} now={Date.now()} value="max" label="Processor over the last 5 minutes" />

   `points`: oldest first; their values are shares of `top` (1 unless told:
   0..1); `value`: how a column's samples become one bar (`max` for a load,
   `last` for a level); `size`: `md` (56 px) or `sm` (28 px, a KPI card's). */
import { cn } from '~/shared/lib/cn'
import {
  CHART_COLUMNS, CHART_SPAN_MS, chartColumns, type ColumnValue, type TimePoint,
} from '~/shared/time-chart-model'

const HEIGHT = 56
const BOX = { md: 'h-14', sm: 'h-7' } as const
/** A column with nothing (or zero) still shows as a hairline. */
const FLOOR = 1

export function TimeChart({
  points, now, spanMs = CHART_SPAN_MS, columns = CHART_COLUMNS, value = 'max', top = 1, size = 'md', label, className,
}: {
  points: readonly TimePoint[]
  /** The value at the top of the scale. */
  top?: number
  size?: keyof typeof BOX
  /** The chart's right edge, ms since 1970. */
  now: number
  spanMs?: number
  columns?: number
  value?: ColumnValue
  label: string
  className?: string
}) {
  const shares = top === 1 ? points : points.map(p => ({ at: p.at, value: top > 0 ? p.value / top : 0 }))
  const bars = chartColumns(shares, { now, spanMs, columns, value })
  const newest = bars.findLastIndex(v => v !== null)
  return (
    <figure role="img" aria-label={label} data-time-chart className={cn('min-w-0', className)}>
      <svg aria-hidden viewBox={`0 0 ${columns} ${HEIGHT}`} preserveAspectRatio="none" className={cn('block w-full', BOX[size])}>
        <rect x={0} y={HEIGHT - FLOOR} width={columns} height={FLOOR} className="fill-border" />
        {bars.map((v, i) => {
          if (v === null) return null
          const h = Math.max(FLOOR, v * HEIGHT)
          return (
            <rect key={i} x={i + 0.1} y={HEIGHT - h} width={0.8} height={h}
              className={i === newest ? 'fill-primary' : 'fill-muted-foreground/50'} />
          )
        })}
      </svg>
    </figure>
  )
}
