/* Numbers at a glance (the Overview and Processes): `StatStrip` + `Stat`
   (equal transparent `stage-panel` KPI cards with quiet 1 px outline, top label
   + 14 px icon, 24 px medium tabular figure, 11 px concise facts); `StatCard`
   (one number told more fully with a chart); `DayBars` (small bar chart of a
   few days in inline SVG, one series, the last day in the accent, nothing to
   hover; docs/DESIGN.md §14). */
import type { ReactNode } from 'react'

import { cn } from '~/shared/lib/cn'

import { Panel, PanelHeader } from './panel'
import { Skeleton } from './skeleton'
import { withHint } from './hint'

export function StatStrip({ cols = 3, children }: { cols?: 3 | 4; children: ReactNode }) {
  return (
    <section
      data-slot="stat-strip"
      className={cn(
        'grid min-w-0 grid-cols-1 gap-3',
        cols === 4 ? 'sm:grid-cols-2 lg:grid-cols-4' : 'sm:grid-cols-3',
      )}
    >
      {children}
    </section>
  )
}

/** Joins facts with « · » so a line breaks only after a separator: the
 *  spaces inside a fact and before the dot do not break. */
const NO_BREAK = '\u00a0'
const factsLine = (facts: readonly string[]) => facts.map(f => f.replaceAll(' ', NO_BREAK)).join(`${NO_BREAK}· `)

const isStringList = (v: unknown): v is readonly string[] => Array.isArray(v) && v.every(item => typeof item === 'string')

/** `value` null while it comes; `note` one line, a list of facts joined with
 *  « · », or custom inline metadata (e.g. status dot + count); `visual` a
 *  quiet bottom micro-chart band. */
export function Stat({ icon, label, value, note, visual, hint }: {
  icon: ReactNode
  label: string
  value: ReactNode | null
  note?: ReactNode | readonly string[]
  visual?: ReactNode
  /** What the number counts, on hover over the card. */
  hint?: string
}) {
  return withHint(
    <div className="flex min-w-0 flex-col gap-1.5 rounded-2xl stage-panel px-4 py-3">
      <span className="flex items-center justify-between gap-2 text-xs text-muted-foreground [&>svg]:size-3.5 [&>svg]:shrink-0">
        <span className="truncate">{label}</span>
        {icon}
      </span>
      {value === null
        ? <Skeleton className="my-1.5 h-5 w-20" />
        : <span className="truncate text-2xl font-medium tracking-tight text-foreground tabular-nums animate-fade-in motion-reduce:animate-none">{value}</span>}
      {typeof note === 'string'
        ? <span className="truncate text-2xs text-muted-foreground tabular-nums animate-fade-in motion-reduce:animate-none">{note}</span>
        : isStringList(note)
          ? note.length > 0
            ? <span className="text-2xs text-muted-foreground tabular-nums animate-fade-in motion-reduce:animate-none">{factsLine(note)}</span>
            : <span className="h-4" />
          : note
            ? <span className="flex min-w-0 items-center text-2xs text-muted-foreground tabular-nums animate-fade-in motion-reduce:animate-none">{note}</span>
            : <span className="h-4" />}
      {visual ? (
        <div data-slot="stat-visual" className="pointer-events-none mt-auto flex h-7 items-end">
          {visual}
        </div>
      ) : null}
    </div>,
    hint,
  )
}

/** The number, and quieter after it what it counts («12 min today»); a
 *  skeleton of its size while it comes. */
function Figure({ value, unit }: { value: string | null; unit?: string }) {
  if (value === null) return <Skeleton className="my-1 h-4 w-20" />
  return (
    <span className="flex min-w-0 items-baseline gap-1.5 animate-fade-in motion-reduce:animate-none">
      <span className="truncate text-base font-medium text-foreground tabular-nums">{value}</span>
      {unit ? <span className="min-w-0 truncate text-xs text-muted-foreground">{unit}</span> : null}
    </span>
  )
}

/** `value` and `note` null while they come; `children` show the number (a
 *  chart, a line of its state). */
export function StatCard({ icon, title, value, unit, note, children }: {
  icon: ReactNode
  title: string
  value: string | null
  unit?: string
  note: ReactNode | null
  children?: ReactNode
}) {
  return (
    <Panel className="flex flex-col gap-1">
      <PanelHeader icon={icon} title={title} className="mb-2" />
      <Figure value={value} unit={unit} />
      {note === null
        ? <Skeleton className="my-0.5 h-3 w-40" />
        : <span className="text-xs text-muted-foreground tabular-nums animate-fade-in motion-reduce:animate-none">{note}</span>}
      {children ? <div className="mt-3 flex flex-col gap-2">{children}</div> : null}
    </Panel>
  )
}

const BAR_GAP = 2
const BAR_W = { sm: 6, md: 20 } as const
const BAR_H = { sm: 16, md: 56 } as const
/** A day with nothing shows as a hairline on the baseline. */
const FLOOR = 1

/** `values` oldest first; `labels` under the bars (`md`); `label` says the
 *  whole chart in words for a screen reader. */
export function DayBars({ values, labels, label, size = 'md' }: {
  values: number[]
  labels?: string[]
  label: string
  size?: 'sm' | 'md'
}) {
  const w = BAR_W[size]
  const h = BAR_H[size]
  const max = Math.max(...values, 0)
  const width = values.length * (w + BAR_GAP) - BAR_GAP
  const last = values.length - 1
  return (
    <figure className={cn('flex flex-col gap-1', size === 'md' && 'w-full')} aria-label={label} role="img">
      <svg aria-hidden viewBox={`0 0 ${width} ${h}`} preserveAspectRatio="none"
        className={size === 'md' ? 'h-14 w-full' : 'h-4 w-12'}>
        {values.map((v, i) => {
          const bar = max > 0 ? Math.max(FLOOR, (v / max) * h) : FLOOR
          return (
            <rect key={i} x={i * (w + BAR_GAP)} y={h - bar} width={w} height={bar} rx={v > 0 ? 1 : 0}
              className={v === 0 ? 'fill-border' : i === last ? 'fill-primary' : 'fill-muted-foreground/50'} />
          )
        })}
      </svg>
      {labels ? (
        <figcaption aria-hidden className="flex text-center text-3xs text-muted-foreground">
          {labels.map((l, i) => <span key={i} className={cn('min-w-0 flex-1', i === last && 'text-foreground')}>{l}</span>)}
        </figcaption>
      ) : null}
    </figure>
  )
}
