/* Quiet micro-visualizations for KPI cards (docs/DESIGN.md §14):
   `Sparkline` (smooth hairline SVG + vertical currentColor fade),
   `ProportionBar` (thin two-segment ratio bar), and `StatusSegments`
   (capped row of active/inactive profile pills). All visuals are purely
   decorative (`aria-hidden`) and use only existing semantic tokens. */
import { useId } from 'react'

import { cn } from '~/shared/lib/cn'

export const SPARKLINE_WIDTH = 120
export const SPARKLINE_HEIGHT = 28
export const MAX_STATUS_SEGMENTS = 16

const STROKE_WIDTH = 1.5
const STROKE_PAD_TOP = 2
const BASELINE_Y = SPARKLINE_HEIGHT - STROKE_WIDTH
const FLAT_ACTIVE_Y = 20
const FILL_TOP_OPACITY = 0.14
const FILL_BOTTOM_OPACITY = 0

export type SparklinePaths = {
  line: string
  area: string
  idle: boolean
}

const fmt = (n: number) => Number(n.toFixed(2)).toString()
const clampPositive = (v: number) => (Number.isFinite(v) && v > 0 ? v : 0)

/** Computes the smooth stroke and closed area SVG paths for a sparkline series. */
export function buildSparklinePaths(values: readonly number[]): SparklinePaths {
  const clean = values.map(clampPositive)
  if (clean.length === 0) {
    return {
      line: `M0,${fmt(BASELINE_Y)} L${SPARKLINE_WIDTH},${fmt(BASELINE_Y)}`,
      area: '',
      idle: true,
    }
  }

  let min = clean[0]
  let max = clean[0]
  for (const v of clean) {
    if (v < min) min = v
    if (v > max) max = v
  }

  if (max === 0) {
    return {
      line: `M0,${fmt(BASELINE_Y)} L${SPARKLINE_WIDTH},${fmt(BASELINE_Y)}`,
      area: '',
      idle: true,
    }
  }

  if (clean.length === 1 || min === max) {
    const line = `M0,${FLAT_ACTIVE_Y} L${SPARKLINE_WIDTH},${FLAT_ACTIVE_Y}`
    return {
      line,
      area: `${line} L${SPARKLINE_WIDTH},${SPARKLINE_HEIGHT} L0,${SPARKLINE_HEIGHT} Z`,
      idle: false,
    }
  }

  const spanY = BASELINE_Y - STROKE_PAD_TOP
  const stepX = SPARKLINE_WIDTH / (clean.length - 1)
  const points = clean.map((v, i) => ({
    x: i * stepX,
    y: BASELINE_Y - (v / max) * spanY,
  }))

  let line = `M${fmt(points[0].x)},${fmt(points[0].y)}`
  for (let i = 1; i < points.length; i++) {
    const prev = points[i - 1]
    const curr = points[i]
    const midX = fmt((prev.x + curr.x) / 2)
    line += ` C${midX},${fmt(prev.y)} ${midX},${fmt(curr.y)} ${fmt(curr.x)},${fmt(curr.y)}`
  }

  return {
    line,
    area: `${line} L${SPARKLINE_WIDTH},${SPARKLINE_HEIGHT} L0,${SPARKLINE_HEIGHT} Z`,
    idle: false,
  }
}

export type SparklineTone = 'accent' | 'ok' | 'muted'

const SPARKLINE_TONE: Record<SparklineTone, string> = {
  accent: 'text-primary/70',
  ok: 'text-success opacity-80',
  muted: 'text-foreground/32',
}

/** Crisp responsive hairline sparkline with subtle currentColor vertical fade. */
export function Sparkline({ values, tone = 'muted', className }: {
  values: readonly number[]
  tone?: SparklineTone
  className?: string
}) {
  const gradId = useId()
  const { line, area, idle } = buildSparklinePaths(values)
  return (
    <svg aria-hidden="true" data-slot="sparkline"
      viewBox={`0 0 ${SPARKLINE_WIDTH} ${SPARKLINE_HEIGHT}`}
      preserveAspectRatio="none"
      className={cn('block h-7 w-full', SPARKLINE_TONE[tone], className)}>
      <defs>
        <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="currentColor" stopOpacity={FILL_TOP_OPACITY} />
          <stop offset="100%" stopColor="currentColor" stopOpacity={FILL_BOTTOM_OPACITY} />
        </linearGradient>
      </defs>
      {area ? <path d={area} fill={`url(#${gradId})`} /> : null}
      <path d={line} fill="none" stroke="currentColor" strokeWidth={STROKE_WIDTH}
        strokeLinecap="round" strokeLinejoin="round" vectorEffect="non-scaling-stroke"
        className={idle ? 'opacity-40' : undefined} />
    </svg>
  )
}

/** Percentage widths of a 2-segment proportional bar, safe for zero/invalid totals. */
export function proportionWidths(primary: number, secondary: number): {
  primaryPct: number
  secondaryPct: number
} {
  const p = clampPositive(primary)
  const s = clampPositive(secondary)
  const total = p + s
  if (total <= 0) return { primaryPct: 0, secondaryPct: 0 }
  return {
    primaryPct: (p / total) * 100,
    secondaryPct: (s / total) * 100,
  }
}

/** Thin 2-segment proportional bar (e.g. profiles vs images disk split). */
export function ProportionBar({ primary, secondary, className }: {
  primary: number
  secondary: number
  className?: string
}) {
  const { primaryPct, secondaryPct } = proportionWidths(primary, secondary)
  return (
    <div aria-hidden="true" data-slot="proportion-bar"
      className={cn('flex h-1 w-full gap-px overflow-hidden rounded-xs bg-foreground/8', className)}>
      {primaryPct > 0 ? (
        <span data-segment="primary" className="h-full rounded-xs bg-primary/70"
          style={{ width: `${primaryPct}%` }} />
      ) : null}
      {secondaryPct > 0 ? (
        <span data-segment="secondary" className="h-full rounded-xs bg-foreground/32"
          style={{ width: `${secondaryPct}%` }} />
      ) : null}
    </div>
  )
}

/** Visible segment count and active segment count, capped cleanly at `max`. */
export function statusSegments(active: number, total: number, max = MAX_STATUS_SEGMENTS): {
  count: number
  activeCount: number
} {
  const safeMax = Number.isFinite(max) ? Math.max(1, Math.floor(max)) : MAX_STATUS_SEGMENTS
  const safeTotal = Number.isFinite(total) ? Math.max(0, Math.floor(total)) : 0
  const safeActive = Number.isFinite(active) ? Math.max(0, Math.min(safeTotal, Math.floor(active))) : 0
  if (safeTotal === 0) return { count: 0, activeCount: 0 }
  if (safeTotal <= safeMax) return { count: safeTotal, activeCount: safeActive }
  if (safeActive === 0) return { count: safeMax, activeCount: 0 }
  if (safeActive === safeTotal) return { count: safeMax, activeCount: safeMax }
  const scaled = Math.round((safeActive / safeTotal) * safeMax)
  return {
    count: safeMax,
    activeCount: Math.max(1, Math.min(safeMax - 1, scaled)),
  }
}

/** Row of thin pill segments showing active vs inactive items, capped at `max`. */
export function StatusSegments({ active, total, max = MAX_STATUS_SEGMENTS, className }: {
  active: number
  total: number
  max?: number
  className?: string
}) {
  const { count, activeCount } = statusSegments(active, total, max)
  if (count === 0) {
    return (
      <div aria-hidden="true" data-slot="status-segments"
        className={cn('h-1 w-full rounded-xs bg-foreground/8', className)} />
    )
  }
  return (
    <div aria-hidden="true" data-slot="status-segments"
      className={cn('flex h-1 w-full items-center gap-1', className)}>
      {Array.from({ length: count }, (_, i) => {
        const isActive = i < activeCount
        return (
          <span key={i} data-active={isActive ? 'true' : 'false'}
            className={cn('h-1 min-w-0 flex-1 rounded-xs',
              isActive ? 'bg-success opacity-80' : 'bg-foreground/16')} />
        )
      })}
    </div>
  )
}
