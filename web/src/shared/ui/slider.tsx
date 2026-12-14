/* A range slider (docs/DESIGN.md §1): the native range input with the
   console's look (`.settings-slider` paints the passed part itself — the
   fraction and a fill offset to the thumb's centre), and optional words at
   its two ends. The value is written by the caller when the person lets go
   (`onCommit`: pointer up, key up, blur). */
import type { CSSProperties } from 'react'
import { cn } from '~/shared/lib/cn'

export function Slider({ id, value, min = 0, max = 100, step = 1, label, start, end, onChange, onCommit, className }: {
  id?: string
  value: number
  min?: number
  max?: number
  step?: number
  /** The accessible name. */
  label: string
  /** Words at the low and high ends («lenient», «strict»). */
  start?: string
  end?: string
  onChange: (next: number) => void
  onCommit?: () => void
  className?: string
}) {
  const ratio = max > min ? (value - min) / (max - min) : 0
  const style = {
    '--settings-slider-progress': `${ratio * 100}%`,
    '--settings-slider-fill-offset': `${0.5 - ratio}rem`,
  } as CSSProperties
  return (
    <span className={cn('flex min-w-0 items-center gap-2 text-xs text-muted-foreground', className)}>
      {start ? <span aria-hidden>{start}</span> : null}
      <input id={id} type="range" aria-label={label} className="settings-slider min-w-0 flex-1"
        min={min} max={max} step={step} value={value} style={style}
        onChange={e => onChange(Number(e.target.value))}
        onPointerUp={onCommit} onKeyUp={onCommit} onBlur={onCommit} />
      {end ? <span aria-hidden>{end}</span> : null}
    </span>
  )
}
