/* A live chart of one number over the last minute (docs/DESIGN.md §14), for
   a number that is mostly small: a quiet area under a line across the whole
   width from the first sample on (the samples so far share the width until
   the window is full, then it slides), the newest a dot in the accent. Its
   scale follows what the window holds — up to a round number just above the
   highest sample, never below `floor` — and says so quietly under its right
   end («up to 20 %»), so a low load still has a shape and the scale is never a
   secret. Nothing to hover; the whole chart is said in words for a screen
   reader. */
import { cn } from '~/shared/lib/cn'

import { Dot } from './dot'

/** One sample: its number (rising) and its value. */
export type LivePoint = { seq: number; value: number }

/** The chart's own units: stretched to its box, the line kept thin. */
const WIDTH = 360
const HEIGHT = 56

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

export type Rounding = 'decimal' | 'binary'

/** The top of the scale for these samples. */
export function scaleTop(points: readonly LivePoint[], floor: number, rounding: Rounding = 'decimal'): number {
  const most = Math.max(floor, ...points.map(p => p.value))
  return rounding === 'binary' ? binaryCeil(most) : niceCeil(most)
}

/** `points` oldest first, at most `slots` of them. */
export function LiveArea({ points, slots, floor, rounding = 'decimal', scaleLabel, label, className }: {
  points: LivePoint[]
  slots: number
  /** The least the scale goes up to (a load this low reads as low). */
  floor: number
  /** Round numbers in tens (a share) or in twos (bytes). */
  rounding?: Rounding
  /** The scale's top in words («up to 20 %»). */
  scaleLabel: (top: number) => string
  label: string
  className?: string
}) {
  const shown = points.slice(-slots)
  const top = scaleTop(shown, floor, rounding)
  const y = (v: number) => HEIGHT - Math.min(1, Math.max(0, v / top)) * (HEIGHT - 1) - 0.5
  // One sample is a level line; more share the width.
  const xs = shown.length > 1 ? shown.map((_, i) => (i * WIDTH) / (shown.length - 1)) : [0, WIDTH]
  const ys = shown.length > 1 ? shown.map(p => y(p.value)) : shown.length ? [y(shown[0].value), y(shown[0].value)] : []
  const line = ys.map((v, i) => `${i ? 'L' : 'M'}${xs[i].toFixed(1)},${v.toFixed(1)}`).join('')
  const last = ys.at(-1)
  return (
    <figure role="img" aria-label={label} className={cn('min-w-0', className)}>
      <div className="relative">
        <svg aria-hidden viewBox={`0 0 ${WIDTH} ${HEIGHT}`} preserveAspectRatio="none" className="block h-14 w-full overflow-visible">
          <rect x={0} y={HEIGHT - 1} width={WIDTH} height={1} className="fill-border" />
          {line ? (
            <>
              <path d={`${line}L${WIDTH},${HEIGHT}L0,${HEIGHT}Z`} className="fill-muted-foreground/16" />
              <path d={line} vectorEffect="non-scaling-stroke" strokeWidth={1.5} strokeLinejoin="round"
                className="fill-none stroke-muted-foreground" />
            </>
          ) : null}
        </svg>
        {last !== undefined ? (
          <Dot aria-hidden tone="active" className="absolute end-0 translate-x-1/2 -translate-y-1/2"
            style={{ top: `${(last / HEIGHT) * 100}%` }} />
        ) : null}
      </div>
      <figcaption aria-hidden className="mt-1 h-4 text-end text-2xs text-muted-foreground tabular-nums">
        {shown.length ? scaleLabel(top) : null}
      </figcaption>
    </figure>
  )
}
