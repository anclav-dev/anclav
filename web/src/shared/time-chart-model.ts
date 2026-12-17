/* The shared time chart's data (`shared/ui/time-chart.tsx`) as plain data:
   samples over time, laid into a fixed number of columns across the span the
   chart shows (5 minutes by default), each column the samples in it reduced
   to one value — the highest for a load that spikes (processor), the latest
   for a level (memory). A column with no sample stays empty. */

/** One reading: when (ms since 1970) and its share of the scale, 0..1. */
export type TimePoint = { at: number; value: number }

/** How a column's samples become one value. */
export type ColumnValue = 'max' | 'last'

/** The span a chart shows unless told otherwise: the last 5 minutes. */
export const CHART_SPAN_MS = 5 * 60_000
/** Columns across the span: 2 seconds each over 5 minutes. */
export const CHART_COLUMNS = 150

export function chartColumns(points: readonly TimePoint[], { now, spanMs = CHART_SPAN_MS, columns = CHART_COLUMNS, value = 'max' }: {
  now: number
  spanMs?: number
  columns?: number
  value?: ColumnValue
}): (number | null)[] {
  const out: (number | null)[] = Array.from({ length: columns }, () => null)
  const start = now - spanMs
  const width = spanMs / columns
  for (const p of points) {
    if (p.at <= start || p.at > now) continue
    const i = Math.min(columns - 1, Math.floor((p.at - start) / width))
    const v = Math.min(1, Math.max(0, p.value))
    const had = out[i]
    out[i] = had === null ? v : value === 'max' ? Math.max(had, v) : v
  }
  return out
}

/** The round number at or above `x`: 1, 2 or 5 times a power of ten. */
export function niceCeil(x: number): number {
  if (!(x > 0)) return 0
  const power = 10 ** Math.floor(Math.log10(x))
  const m = x / power
  // A float's rounding (0.3 / 0.1 = 2.9999…) must not push a step up.
  const step = [1, 2, 5, 10].find(s => m <= s * (1 + 1e-9)) ?? 10
  return step * power
}

/** The power of two at or above `x` (memory: 256 MB, 512 MB, 1 GB…). */
export function binaryCeil(x: number): number {
  return x > 0 ? 2 ** Math.ceil(Math.log2(x) - 1e-9) : 0
}
