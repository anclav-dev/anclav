/* Sizes, counts and times as the interface language writes them, through
   `Intl`: its units, its decimal sign, its date order; «14:05» everywhere a
   clock is shown. One formatter per kind and language, made once; nothing
   here picks words of its own, so every place shows a value the same way.

   Sizes are counted as the computer's own tools show them, so a number
   matches what it is compared with: memory in 1024s (a 4096 MiB machine is
   «4 GB», like the system's memory figures), disk use, files, downloads and
   traffic in 1000s (like the system's file manager). */
import { locale } from './i18n'

export const KIB = 1024
export const MIB = KIB * KIB
export const GIB = MIB * KIB

const SIZE_UNITS = ['byte', 'kilobyte', 'megabyte', 'gigabyte', 'terabyte'] as const
export type SizeUnitName = (typeof SIZE_UNITS)[number]

const made = new Map<string, Intl.NumberFormat | Intl.DateTimeFormat>()

/** The formatter for these options in the interface language, made once. */
function numbers(options: Intl.NumberFormatOptions): Intl.NumberFormat {
  const key = `n|${locale()}|${JSON.stringify(options)}`
  let f = made.get(key) as Intl.NumberFormat | undefined
  if (!f) made.set(key, (f = new Intl.NumberFormat(locale(), options)))
  return f
}

function dates(options: Intl.DateTimeFormatOptions): Intl.DateTimeFormat {
  const key = `d|${locale()}|${JSON.stringify(options)}`
  let f = made.get(key) as Intl.DateTimeFormat | undefined
  if (!f) made.set(key, (f = new Intl.DateTimeFormat(locale(), options)))
  return f
}

/** `value` in `unit` with at most `digits` after the point: «1.5 GB», «768 MB»;
 *  bytes in full words, which every language has («512 bytes»). */
export function unitText(value: number, unit: SizeUnitName, digits = 1): string {
  const unitDisplay = unit === 'byte' ? 'long' : 'short'
  return numbers({ style: 'unit', unit, unitDisplay, maximumFractionDigits: digits }).format(value)
}

/** Digits after the point a size shows: one below 100 of a unit above bytes. */
const sizeDigits = (step: number, value: number) => (step === 0 || value >= 100 ? 0 : 1)

/** `bytes` counted in steps of `base`, in the unit it reads best in. */
function scaledText(bytes: number, base: number): string {
  let value = Math.max(0, bytes)
  let step = 0
  // Up a unit while this one would show `base` or more once rounded: «1000 kB» is «1 MB».
  while (step < SIZE_UNITS.length - 1 && Number(value.toFixed(sizeDigits(step, value))) >= base) {
    value /= base
    step += 1
  }
  return unitText(value, SIZE_UNITS[step]!, sizeDigits(step, value))
}

/** Memory in bytes, counted in 1024s as the system counts memory: «444 MB»,
 *  «2.8 GB» (a machine's use and its memory read alike). */
export function memoryText(bytes: number): string {
  return scaledText(bytes, KIB)
}

/** A size on disk, of a file, a download or traffic, counted in 1000s as the
 *  system's file manager does: «512 bytes», «640 kB», «1.5 MB», «12.3 GB». */
export function sizeText(bytes: number): string {
  return scaledText(bytes, 1000)
}

/** A number with at most `digits` after the point and no grouping, as a field
 *  holds it («1,5» in Russian). */
export function fieldNumber(value: number, digits: number): string {
  return numbers({ maximumFractionDigits: digits, useGrouping: false }).format(value)
}

/** A number with exactly `digits` after the point: «0.0», «182.4». */
export function fixedNumber(value: number, digits: number): string {
  return numbers({ minimumFractionDigits: digits, maximumFractionDigits: digits }).format(value)
}

/** A large count, short: «950», «1.2K», «2.3M» (the language's own marks). */
export function compactCount(n: number): string {
  return numbers({ notation: 'compact', maximumFractionDigits: 1 }).format(n)
}

/** A short span: «850 ms», «4.2 s», «1 min», «3 min 5 s». */
export function spanText(ms: number): string {
  const unit = (value: number, name: 'millisecond' | 'second' | 'minute', digits = 0) =>
    numbers({ style: 'unit', unit: name, unitDisplay: 'short', maximumFractionDigits: digits }).format(value)
  const clamped = Math.max(0, ms)
  if (Math.round(clamped) < 1000) return unit(Math.round(clamped), 'millisecond')
  if (Math.round(clamped / 100) < 600) return unit(clamped / 1000, 'second', 1)
  const seconds = Math.round(clamped / 1000)
  const minutes = Math.floor(seconds / 60)
  const rem = seconds % 60
  return rem === 0 ? unit(minutes, 'minute') : `${unit(minutes, 'minute')} ${unit(rem, 'second')}`
}

/** The clock at `ms` on the 24-hour dial: «14:05», with `seconds` «14:05:09». */
export function clockText(ms: number, { seconds = false }: { seconds?: boolean } = {}): string {
  return dates({ hour: '2-digit', minute: '2-digit', ...(seconds ? { second: '2-digit' } : {}), hourCycle: 'h23' }).format(ms)
}

/** The day of `ms`: «12 Dec»; with `year` «12 Dec 2026»; with `clock` the
 *  clock after it as the language joins them («12 Dec, 14:05»). */
export function dayText(ms: number, { year = false, clock = false }: { year?: boolean; clock?: boolean } = {}): string {
  return dates({
    day: 'numeric',
    month: 'short',
    ...(year ? { year: 'numeric' } : {}),
    ...(clock ? { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' } : {}),
  }).format(ms)
}
