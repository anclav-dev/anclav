/* Interactive HSV colour picker in a `popup-surface` Popover: 2D saturation /
   brightness plane, hue spectrum bar, validated hex input, curated swatches
   and reset action. Zero external colour-picker dependencies; all colour
   literals and math live in `shared/color-math`. */
import { useRef, useState, type KeyboardEvent, type PointerEvent } from 'react'
import { Undo2Icon } from 'lucide-react'

import {
  hexToHsv, hsvToHex, HUE_SPECTRUM_GRADIENT, normalizeHex,
  PICKER_THUMB_BORDER, PICKER_THUMB_SHADOW, svPaletteBackground, type Hsv,
} from '~/shared/color-math'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { Button } from '~/shared/ui/button'
import { Input } from '~/shared/ui/input'
import { Popover, PopoverPopup, PopoverTrigger } from '~/shared/ui/popover'

export type ColorPickerProps = {
  /** Current custom hex (`#rrggbb`), or empty string when using default. */
  value: string
  /** Fallback default hex (`#rrggbb`) shown when `value` is empty. */
  defaultHex: string
  /** Accessible name of the colour control (e.g. «Background»). */
  label: string
  /** Quick swatches offered below the hex input. */
  swatches: readonly string[]
  /** Called with normalized `#rrggbb`, or `''` when reset to default. */
  onChange: (next: string) => void
}

const clamp = (n: number, min: number, max: number) => Math.min(max, Math.max(min, n))

export function ColorPicker({ value, defaultHex, label, swatches, onChange }: ColorPickerProps) {
  const resolved = normalizeHex(value) ?? defaultHex
  const [hsv, setHsv] = useState<Hsv>(() => hexToHsv(resolved))
  const [draft, setDraft] = useState(() => resolved.toUpperCase())
  const [invalid, setInvalid] = useState(false)
  const [tracked, setTracked] = useState(resolved)

  // Keep local HSV + draft synced when the external value changes (presets, reset),
  // without discarding the user's hue while dragging into black or white.
  if (tracked !== resolved) {
    setTracked(resolved)
    if (hsvToHex(hsv) !== resolved) setHsv(hexToHsv(resolved))
    setDraft(resolved.toUpperCase())
    setInvalid(false)
  }

  const commitHex = (hex: string) => {
    const next = hex === defaultHex ? '' : hex
    setTracked(hex)
    setDraft(hex.toUpperCase())
    setInvalid(false)
    onChange(next)
  }

  const updateHsv = (next: Hsv) => {
    setHsv(next)
    commitHex(hsvToHex(next))
  }

  const applyDraft = (raw: string, allowShort: boolean) => {
    const trimmed = raw.trim()
    const clean = normalizeHex(trimmed)
    const fullHex = /^#?[0-9a-fA-F]{6}$/.test(trimmed)
    if (clean && (allowShort || fullHex)) {
      setHsv(hexToHsv(clean))
      commitHex(clean)
      return true
    }
    return false
  }

  const isCustom = value !== '' && resolved !== defaultHex

  const resetDraft = () => {
    setDraft(resolved.toUpperCase())
    setInvalid(false)
  }

  return (
    <Popover onOpenChange={open => { if (!open) resetDraft() }}>
      <PopoverTrigger
        aria-label={t('{label} colour: {hex}', { label, hex: resolved.toUpperCase() })}
        className={cn(
          'inline-flex h-8 cursor-pointer items-center gap-2 rounded-md border border-input bg-field px-2 font-mono text-xs text-foreground transition-[border-color] duration-hover ease-out sm:h-7',
          'any-hover:border-foreground/32 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
        )}
      >
        <span aria-hidden className="size-4 shrink-0 rounded-xs border border-border"
          style={{ backgroundColor: resolved }} />
        <span className="tabular-nums">{resolved.toUpperCase()}</span>
      </PopoverTrigger>
      <PopoverPopup align="end" width="sm" padding="compact" aria-label={t('{label} colour palette', { label })}>
        <div className="flex flex-col gap-3 py-1">
          <SaturationValuePlane hsv={hsv} color={resolved} label={label} onChange={updateHsv} />
          <HueBar hue={hsv.h} label={label} onChange={h => updateHsv({ ...hsv, h })} />
          <HexInputRow
            color={resolved}
            draft={draft}
            invalid={invalid}
            label={label}
            onDraftChange={text => {
              setDraft(text)
              if (!applyDraft(text, false)) setInvalid(text.trim().length > 0 && !/^#?[0-9a-fA-F]{0,6}$/.test(text.trim()))
            }}
            onCommit={() => { if (!applyDraft(draft, true)) setInvalid(true) }}
          />
          <SwatchGrid
            swatches={swatches}
            activeHex={resolved}
            onPick={swatch => {
              setHsv(hexToHsv(swatch))
              commitHex(swatch)
            }}
          />
          <div className="flex items-center justify-between border-t border-border/60 pt-2">
            <span className="font-mono text-2xs text-muted-foreground tabular-nums">
              {defaultHex.toUpperCase()}
            </span>
            <Button size="xs" variant="ghost" disabled={!isCustom}
              onClick={() => {
                setHsv(hexToHsv(defaultHex))
                commitHex(defaultHex)
              }}>
              <Undo2Icon className="size-3" />
              {t('Reset to default')}
            </Button>
          </div>
        </div>
      </PopoverPopup>
    </Popover>
  )
}

function HexInputRow({ color, draft, invalid, label, onDraftChange, onCommit }: {
  color: string
  draft: string
  invalid: boolean
  label: string
  onDraftChange: (text: string) => void
  onCommit: () => void
}) {
  return (
    <div className="flex flex-col gap-1">
      <div className="flex items-center gap-2">
        <span aria-hidden className="size-6 shrink-0 rounded-sm border border-border"
          style={{ backgroundColor: color }} />
        <Input size="sm" value={draft} maxLength={7} spellCheck={false} autoComplete="off"
          aria-label={t('{label} hex colour', { label })}
          aria-invalid={invalid || undefined}
          className="flex-1 font-mono uppercase tabular-nums"
          onChange={e => onDraftChange(e.currentTarget.value)}
          onBlur={onCommit}
          onKeyDown={e => { if (e.key === 'Enter') { e.preventDefault(); onCommit() } }} />
      </div>
      {invalid ? (
        <span role="alert" className="text-2xs text-destructive-foreground">
          {t('Enter a valid hex colour, e.g. #DD6300')}
        </span>
      ) : null}
    </div>
  )
}

function SwatchGrid({ swatches, activeHex, onPick }: {
  swatches: readonly string[]
  activeHex: string
  onPick: (hex: string) => void
}) {
  return (
    <div className="grid grid-cols-8 gap-1.5" role="group" aria-label={t('Quick swatches')}>
      {swatches.map(swatch => {
        const active = swatch === activeHex
        return (
          <button key={swatch} type="button"
            aria-label={swatch.toUpperCase()}
            aria-pressed={active}
            onClick={() => onPick(swatch)}
            style={{ backgroundColor: swatch }}
            className={cn(
              'h-6 w-full cursor-pointer rounded-xs border border-border/60 transition-transform',
              'any-hover:hover:scale-105',
              active
                ? 'ring-2 ring-foreground/70 ring-offset-1 ring-offset-popup focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring'
                : 'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
            )} />
        )
      })}
    </div>
  )
}

function SaturationValuePlane({ hsv, color, label, onChange }: {
  hsv: Hsv
  color: string
  label: string
  onChange: (next: Hsv) => void
}) {
  const dragging = useRef(false)
  const pickAt = (el: HTMLDivElement, clientX: number, clientY: number) => {
    const rect = el.getBoundingClientRect()
    if (!rect.width || !rect.height) return
    const s = Math.round(clamp((clientX - rect.left) / rect.width, 0, 1) * 100)
    const v = Math.round(clamp(1 - (clientY - rect.top) / rect.height, 0, 1) * 100)
    onChange({ ...hsv, s, v })
  }

  const onPointerDown = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return
    dragging.current = true
    e.currentTarget.setPointerCapture?.(e.pointerId)
    pickAt(e.currentTarget, e.clientX, e.clientY)
  }

  const onPointerMove = (e: PointerEvent<HTMLDivElement>) => {
    if (!dragging.current) return
    pickAt(e.currentTarget, e.clientX, e.clientY)
  }

  const stopDrag = () => { dragging.current = false }

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const step = e.shiftKey ? 10 : 2
    if (e.key === 'ArrowRight') { e.preventDefault(); onChange({ ...hsv, s: clamp(hsv.s + step, 0, 100) }) }
    else if (e.key === 'ArrowLeft') { e.preventDefault(); onChange({ ...hsv, s: clamp(hsv.s - step, 0, 100) }) }
    else if (e.key === 'ArrowUp') { e.preventDefault(); onChange({ ...hsv, v: clamp(hsv.v + step, 0, 100) }) }
    else if (e.key === 'ArrowDown') { e.preventDefault(); onChange({ ...hsv, v: clamp(hsv.v - step, 0, 100) }) }
  }

  return (
    <div role="slider" tabIndex={0}
      aria-label={t('{label} saturation and brightness', { label })}
      aria-valuemin={0} aria-valuemax={100} aria-valuenow={hsv.s}
      aria-valuetext={t('Saturation {s}%, brightness {v}%', { s: hsv.s, v: hsv.v })}
      data-slot="color-sv-plane"
      onPointerDown={onPointerDown} onPointerMove={onPointerMove}
      onPointerUp={stopDrag} onPointerCancel={stopDrag} onLostPointerCapture={stopDrag}
      onKeyDown={onKeyDown}
      style={{ background: svPaletteBackground(hsv.h) }}
      className="relative h-36 w-full cursor-crosshair touch-none select-none overflow-hidden rounded-md border border-border/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">
      <span aria-hidden
        className="pointer-events-none absolute size-3.5 -translate-x-1/2 -translate-y-1/2 rounded-xs border-2"
        style={{
          left: `${hsv.s}%`,
          top: `${100 - hsv.v}%`,
          backgroundColor: color,
          borderColor: PICKER_THUMB_BORDER,
          boxShadow: PICKER_THUMB_SHADOW,
        }} />
    </div>
  )
}

function HueBar({ hue, label, onChange }: {
  hue: number
  label: string
  onChange: (h: number) => void
}) {
  const dragging = useRef(false)
  const pickAt = (el: HTMLDivElement, clientX: number) => {
    const rect = el.getBoundingClientRect()
    if (!rect.width) return
    const next = Math.round(clamp((clientX - rect.left) / rect.width, 0, 1) * 359)
    onChange(next)
  }

  const onPointerDown = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return
    dragging.current = true
    e.currentTarget.setPointerCapture?.(e.pointerId)
    pickAt(e.currentTarget, e.clientX)
  }

  const onPointerMove = (e: PointerEvent<HTMLDivElement>) => {
    if (!dragging.current) return
    pickAt(e.currentTarget, e.clientX)
  }

  const stopDrag = () => { dragging.current = false }

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const step = e.shiftKey ? 15 : 3
    if (e.key === 'ArrowRight' || e.key === 'ArrowUp') { e.preventDefault(); onChange((hue + step) % 360) }
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') { e.preventDefault(); onChange((hue - step + 360) % 360) }
  }

  return (
    <div role="slider" tabIndex={0}
      aria-label={t('{label} hue', { label })}
      aria-valuemin={0} aria-valuemax={359} aria-valuenow={hue}
      data-slot="color-hue-bar"
      onPointerDown={onPointerDown} onPointerMove={onPointerMove}
      onPointerUp={stopDrag} onPointerCancel={stopDrag} onLostPointerCapture={stopDrag}
      onKeyDown={onKeyDown}
      style={{ background: HUE_SPECTRUM_GRADIENT }}
      className="relative h-3.5 w-full cursor-ew-resize touch-none select-none rounded-sm border border-border/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">
      <span aria-hidden
        className="pointer-events-none absolute top-1/2 h-4 w-2 -translate-x-1/2 -translate-y-1/2 rounded-xs border-2"
        style={{
          left: `${(hue / 359) * 100}%`,
          borderColor: PICKER_THUMB_BORDER,
          boxShadow: PICKER_THUMB_SHADOW,
        }} />
    </div>
  )
}
