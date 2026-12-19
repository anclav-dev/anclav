/* The shared time chart's data (`shared/ui/time-chart.tsx`) as plain data:
   samples over time across the span the chart shows (5 minutes by default),
   reduced to normalized curve points spanning 100% of the chart width with no
   holes or empty left gap, plus monotone cubic spline SVG path builders that
   never overshoot `[0, 1]`. */

/** One reading: when (ms since 1970) and its share of the scale, 0..1. */
export type TimePoint = { at: number; value: number }

/** One normalized point on the plotted curve: both `x` and `y` in `0..1`. */
export type ChartPoint = { x: number; y: number }

/** How a column's samples become one value. */
export type ColumnValue = 'max' | 'last'

/** SVG path strings and anchor coordinates for `TimeChart`. */
export type ChartPaths = {
  line: string
  area: string
  lastY: number
  baselineY: number
  hasSamples: boolean
}

/** The span a chart shows unless told otherwise: the last 5 minutes. */
export const CHART_SPAN_MS = 5 * 60_000
/** Maximum plotted columns across the span: 2 seconds each over 5 minutes. */
export const CHART_COLUMNS = 150

function clamp01(v: number): number {
  return Math.min(1, Math.max(0, v))
}

function fmt(n: number): string {
  return String(Number(n.toFixed(2)))
}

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
    const v = clamp01(p.value)
    const had = out[i]
    out[i] = had === null ? v : value === 'max' ? Math.max(had, v) : v
  }
  return out
}

/** Filters valid readings within `(now - spanMs, now]`, downsamples to at most
 *  `columns` bins when denser, and stretches the available series across `[0, 1]`
 *  so even 1 or 2 initial samples fill 100% of the chart width with no holes. */
export function chartCurvePoints(points: readonly TimePoint[], {
  now, spanMs = CHART_SPAN_MS, columns = CHART_COLUMNS, value = 'max',
}: {
  now: number
  spanMs?: number
  columns?: number
  value?: ColumnValue
}): ChartPoint[] {
  const start = now - spanMs
  const valid: TimePoint[] = []
  for (const p of points) {
    if (p.at <= start || p.at > now || !Number.isFinite(p.value)) continue
    valid.push({ at: p.at, value: clamp01(p.value) })
  }
  if (valid.length === 0) return []
  valid.sort((a, b) => a.at - b.at)

  // Merge samples sharing the exact same timestamp.
  const merged: TimePoint[] = []
  for (const p of valid) {
    const prev = merged.at(-1)
    if (prev && prev.at === p.at) {
      prev.value = value === 'max' ? Math.max(prev.value, p.value) : p.value
    } else {
      merged.push({ at: p.at, value: p.value })
    }
  }
  if (merged.length === 1) {
    const y = merged[0].value
    return [{ x: 0, y }, { x: 1, y }]
  }

  const tMin = merged[0].at
  const tMax = merged[merged.length - 1].at
  const dt = tMax - tMin
  if (merged.length <= columns) {
    const lastIdx = merged.length - 1
    return merged.map((p, i) => ({
      x: dt > 0 ? (p.at - tMin) / dt : i / lastIdx,
      y: p.value,
    }))
  }

  const bins: (number | null)[] = Array.from({ length: columns }, () => null)
  const bucketWidth = dt / columns
  for (const p of merged) {
    const i = dt > 0 ? Math.min(columns - 1, Math.floor((p.at - tMin) / bucketWidth)) : 0
    const had = bins[i]
    bins[i] = had === null ? p.value : value === 'max' ? Math.max(had, p.value) : p.value
  }
  const kept: { idx: number; y: number }[] = []
  for (let i = 0; i < bins.length; i++) {
    const v = bins[i]
    if (v !== null) kept.push({ idx: i, y: v })
  }
  if (kept.length === 0) return []
  if (kept.length === 1) return [{ x: 0, y: kept[0].y }, { x: 1, y: kept[0].y }]
  const firstIdx = kept[0].idx
  const spanIdx = kept[kept.length - 1].idx - firstIdx
  return kept.map((k, i) => ({
    x: spanIdx > 0 ? (k.idx - firstIdx) / spanIdx : i / (kept.length - 1),
    y: k.y,
  }))
}

/** Fritsch-Carlson monotone cubic spline tangents: C1 smooth and strictly
 *  bounded within each segment's `[min(y_i, y_{i+1}), max(y_i, y_{i+1})]`. */
function monotoneTangents(coords: readonly ChartPoint[]): number[] {
  const n = coords.length
  const h: number[] = []
  const d: number[] = []
  for (let i = 0; i < n - 1; i++) {
    const dx = Math.max(1e-6, coords[i + 1].x - coords[i].x)
    h.push(dx)
    d.push((coords[i + 1].y - coords[i].y) / dx)
  }
  const m: number[] = Array.from({ length: n }, () => 0)
  m[0] = d[0]
  m[n - 1] = d[n - 2]
  for (let i = 1; i < n - 1; i++) {
    if (d[i - 1] * d[i] <= 0) {
      m[i] = 0
    } else {
      const w1 = 2 * h[i] + h[i - 1]
      const w2 = h[i] + 2 * h[i - 1]
      m[i] = (w1 + w2) / (w1 / d[i - 1] + w2 / d[i])
    }
  }
  for (let i = 0; i < n - 1; i++) {
    if (Math.abs(d[i]) < 1e-9) {
      m[i] = 0
      m[i + 1] = 0
      continue
    }
    let a = m[i] / d[i]
    let b = m[i + 1] / d[i]
    if (a < 0) { m[i] = 0; a = 0 }
    if (b < 0) { m[i + 1] = 0; b = 0 }
    const sq = a * a + b * b
    if (sq > 9) {
      const tau = 3 / Math.sqrt(sq)
      m[i] = tau * a * d[i]
      m[i + 1] = tau * b * d[i]
    }
  }
  return m
}

/** Builds smooth SVG stroke + closed gradient area paths for normalized points. */
export function buildChartPaths(samples: readonly ChartPoint[], {
  width, height, padTop = 3, padBottom = 3,
}: {
  width: number
  height: number
  padTop?: number
  padBottom?: number
}): ChartPaths {
  const baselineY = height - padBottom
  const plotHeight = Math.max(1, height - padTop - padBottom)
  if (samples.length === 0) {
    return { line: '', area: '', lastY: baselineY, baselineY, hasSamples: false }
  }
  const coords = samples.map(s => ({
    x: clamp01(s.x) * width,
    y: baselineY - clamp01(s.y) * plotHeight,
  }))
  const first = coords[0]
  const last = coords[coords.length - 1]
  let line = `M ${fmt(first.x)} ${fmt(first.y)}`
  if (coords.length === 2) {
    line += ` L ${fmt(last.x)} ${fmt(last.y)}`
  } else {
    const m = monotoneTangents(coords)
    for (let i = 0; i < coords.length - 1; i++) {
      const p0 = coords[i]
      const p1 = coords[i + 1]
      const dx = p1.x - p0.x
      const loY = Math.min(p0.y, p1.y)
      const hiY = Math.max(p0.y, p1.y)
      const cx1 = p0.x + dx / 3
      const cy1 = Math.min(hiY, Math.max(loY, p0.y + (m[i] * dx) / 3))
      const cx2 = p1.x - dx / 3
      const cy2 = Math.min(hiY, Math.max(loY, p1.y - (m[i + 1] * dx) / 3))
      line += ` C ${fmt(cx1)} ${fmt(cy1)} ${fmt(cx2)} ${fmt(cy2)} ${fmt(p1.x)} ${fmt(p1.y)}`
    }
  }
  const area = `${line} L ${fmt(last.x)} ${fmt(baselineY)} L ${fmt(first.x)} ${fmt(baselineY)} Z`
  return { line, area, lastY: last.y, baselineY, hasSamples: true }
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
