/* The one chart of a number over time (docs/DESIGN.md §14): a smooth monotone
   SVG line + soft vertical gradient area across 100% of its container width
   with a subtle baseline and a crisp circular indicator at the newest reading.
   Even with 1 or a few initial samples it spans the full width without holes
   or an empty left void. Nothing to hover; the whole chart is said in words
   for a screen reader.

       <TimeChart points={[{ at, value }]} now={Date.now()} value="max" label="Processor over the last 5 minutes" />

   `points`: oldest first; their values are shares of `top` (1 unless told:
   0..1); `value`: how a bucket's samples reduce (`max` for a load, `last` for
   a level); `size`: `md` (56 px) or `sm` (28 px, a KPI card's). */
import { useId } from 'react'

import { cn } from '~/shared/lib/cn'
import {
  buildChartPaths, CHART_COLUMNS, CHART_SPAN_MS, chartCurvePoints,
  type ColumnValue, type TimePoint,
} from '~/shared/time-chart-model'

const WIDTH = 100
const VIEW_HEIGHT = { md: 56, sm: 28 } as const
const BOX = { md: 'h-14', sm: 'h-7' } as const
const PAD_Y = 3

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
  const rawId = useId()
  const gradId = `tc-${rawId.replace(/[^a-zA-Z0-9_-]/g, '')}`
  const shares = top === 1 ? points : points.map(p => ({ at: p.at, value: top > 0 ? p.value / top : 0 }))
  const samples = chartCurvePoints(shares, { now, spanMs, columns, value })
  const height = VIEW_HEIGHT[size]
  const paths = buildChartPaths(samples, { width: WIDTH, height, padTop: PAD_Y, padBottom: PAD_Y })
  const dotTopPercent = Number(((paths.lastY / height) * 100).toFixed(2))

  return (
    <figure
      role="img"
      aria-label={label}
      data-time-chart
      data-has-samples={paths.hasSamples ? 'true' : 'false'}
      className={cn('relative min-w-0', className)}
    >
      <svg
        aria-hidden
        viewBox={`0 0 ${WIDTH} ${height}`}
        preserveAspectRatio="none"
        className={cn('block w-full text-primary', BOX[size])}
      >
        {paths.hasSamples ? (
          <defs>
            <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor="currentColor" stopOpacity={0.28} />
              <stop offset="100%" stopColor="currentColor" stopOpacity={0} />
            </linearGradient>
          </defs>
        ) : null}
        <line
          data-chart-baseline
          x1={0}
          y1={paths.baselineY}
          x2={WIDTH}
          y2={paths.baselineY}
          strokeWidth={1}
          vectorEffect="non-scaling-stroke"
          className="stroke-border"
        />
        {paths.hasSamples ? (
          <>
            <path data-chart-area d={paths.area} fill={`url(#${gradId})`} />
            <path
              data-chart-line
              d={paths.line}
              fill="none"
              stroke="currentColor"
              strokeWidth={1.5}
              strokeLinecap="round"
              strokeLinejoin="round"
              vectorEffect="non-scaling-stroke"
            />
          </>
        ) : null}
      </svg>
      {paths.hasSamples ? (
        <svg
          aria-hidden
          data-chart-dot
          viewBox="0 0 8 8"
          className="pointer-events-none absolute right-0 size-2 translate-x-1/2 -translate-y-1/2 text-primary"
          style={{ top: `${dotTopPercent}%` }}
        >
          <circle cx={4} cy={4} r={4} fill="currentColor" fillOpacity={0.22} />
          <circle cx={4} cy={4} r={2.25} fill="currentColor" />
        </svg>
      ) : null}
    </figure>
  )
}
