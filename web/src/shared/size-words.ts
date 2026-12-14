/* A memory or disk size in words and in a field: stored in MiB, shown in the
   unit that reads most naturally («1.5 GB», «768 MB») and typed in either,
   with a decimal point or comma and an optional unit after the number
   («1536 MB», «1.5 GB», «2G»; the interface language's own «MB» and «GB» too).
   The command line reads the same words (`crates/domain/src/size_text.rs`). */
import { locale, num, t } from './i18n'

export type SizeUnit = 'mb' | 'gb'

export const MIB_PER_GB = 1024

/** MiB in one of a unit (the app writes both «MB» and «GB» for 1024-based sizes). */
const FACTOR: Record<SizeUnit, number> = { mb: 1, gb: MIB_PER_GB }

/** What a person may write after the number. */
const SUFFIX: Record<string, SizeUnit> = { m: 'mb', mb: 'mb', mib: 'mb', g: 'gb', gb: 'gb', gib: 'gb' }

/** The number in front (a point or comma inside), then the unit, if any. */
const SIZE = /^\s*(\d+(?:[.,]\d+)?|[.,]\d+)\s*(\S*)\s*$/

/** The unit as the interface says it: «MB», or «GB» in the interface language. */
export const unitLabel = (unit: SizeUnit): string => (unit === 'gb' ? t('GB') : t('MB'))

/** The unit a written word names: the usual spellings, or the interface's own. */
function writtenUnit(word: string): SizeUnit | null {
  const w = word.toLowerCase()
  if (w in SUFFIX) return SUFFIX[w]
  return (['mb', 'gb'] as const).find(u => unitLabel(u).toLowerCase() === w) ?? null
}

/** The unit a size reads best in: whole quarters of a GB from 1 GB up are
 *  GB («1.5 GB»), the rest MB («768 MB», «1000 MB»). */
export const naturalUnit = (mib: number): SizeUnit => (mib >= MIB_PER_GB && mib % (MIB_PER_GB / 4) === 0 ? 'gb' : 'mb')

/** «1.5 GB», «768 MB». */
export function sizeWords(mib: number): string {
  const unit = naturalUnit(mib)
  return t(unit === 'gb' ? '{n} GB' : '{n} MB', { n: num(mib / FACTOR[unit], 2) })
}

/** Summary size for host/free/recommended readouts: values >= 1 GB round cleanly
 *  to whole GB («78 GB», «16 GB»), while smaller values stay in MB («512 MB»). */
export function roundedSizeWords(mib: number): string {
  if (mib >= MIB_PER_GB) {
    return t('{n} GB', { n: num(Math.round(mib / MIB_PER_GB), 0) })
  }
  return t('{n} MB', { n: num(Math.round(mib), 0) })
}

/** The size as the number of a field in `unit`, in the interface language's
 *  decimal sign and with digits enough to come back to the same MiB. */
export function inUnit(mib: number, unit: SizeUnit): string {
  return new Intl.NumberFormat(locale(), { maximumFractionDigits: 4, useGrouping: false }).format(mib / FACTOR[unit])
}

/** The unit the text ends with, if it is a known one. */
export function detectUnit(text: string): SizeUnit | null {
  const match = SIZE.exec(text)
  return match ? writtenUnit(match[2]) : null
}

/** What was typed as MiB and the unit it was in (the one written after the
 *  number, else `unit`), or why it is not a size. A fraction of a MiB is
 *  rounded: sizes are kept in whole MiB. The range is the core's to refuse. */
export function parseSizeInput(text: string, unit: SizeUnit): { mib: number; unit: SizeUnit } | string {
  const match = SIZE.exec(text)
  if (!match) return t('Enter a number.')
  const used = match[2] ? writtenUnit(match[2]) : unit
  if (!used) return t('Write the unit as MB or GB.')
  const mib = Math.round(Number(match[1].replace(',', '.')) * FACTOR[used])
  return mib > 0 ? { mib, unit: used } : t('Enter a number above zero.')
}

/** A whole number, for a count (cores). */
export function parseCount(text: string): number | string {
  if (!/^\s*\d+\s*$/.test(text)) return /^\s*\d+[.,]\d+\s*$/.test(text) ? t('Enter a whole number.') : t('Enter a number.')
  return Number(text)
}
