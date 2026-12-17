/* Quiet micro-visualizations for KPI cards (docs/DESIGN.md §14):
   `ProportionBar` (thin two-segment ratio bar) and `StatusSegments`
   (capped row of active/inactive profile pills). A number over time is the
   shared `TimeChart` (`time-chart.tsx`). All visuals are purely decorative
   (`aria-hidden`) and use only existing semantic tokens. */
import { cn } from '~/shared/lib/cn'

export const MAX_STATUS_SEGMENTS = 16

const clampPositive = (v: number) => (Number.isFinite(v) && v > 0 ? v : 0)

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
