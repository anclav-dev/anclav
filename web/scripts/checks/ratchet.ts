/* Baselines that may only shrink (carried over from veil).

   A new project starts with no recorded findings, so for most checks the
   baseline is empty and any finding fails; only the CSS census records
   counts. A deviation from docs/DESIGN.md needs an ADR, not a baseline bump.

   A baseline maps a path to named measurements: how many findings of a rule
   a file has, how long an oversized function is. The check compares today's
   measurements with the recorded ones:

   - a measurement above its recorded value, or one that is not recorded at
     all, is a regression and fails the check;
   - a measurement below its recorded value is an improvement; `--update`
     writes it down so it cannot come back.

   `--update` never raises a value. Moving code to another file shows up as a
   regression in the new file and an improvement in the old one;
   `--accept-moves` re-records the baseline when no measurement name grows in
   total, which is exactly the case for a pure move. */
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join, relative, sep } from 'node:path'
import { fileURLToPath } from 'node:url'

/** The `web/` folder. */
export const WEB_ROOT = join(dirname(fileURLToPath(import.meta.url)), '..', '..')
export const BASELINE_DIR = join(WEB_ROOT, 'scripts', 'checks', 'baselines')

/** path -> measurement name -> value */
export type Measurements = Record<string, Record<string, number>>

export type Comparison = {
  regressions: string[]
  improvements: string[]
}

/** A path relative to `web/`, with forward slashes. */
export function webPath(absolute: string): string {
  return relative(WEB_ROOT, absolute).split(sep).join('/')
}

export function load(path: string): Measurements {
  if (!existsSync(path)) return {}
  const raw = JSON.parse(readFileSync(path, 'utf8')) as Record<string, Record<string, unknown>>
  const out: Measurements = {}
  for (const [file, values] of Object.entries(raw)) {
    out[file] = Object.fromEntries(Object.entries(values).map(([name, v]) => [name, Number(v)]))
  }
  return out
}

/** Sorted, without zero values and empty paths: the file diffs cleanly. */
export function save(path: string, data: Measurements): void {
  const clean: Measurements = {}
  for (const file of Object.keys(data).sort()) {
    const values = Object.entries(data[file]).filter(([, v]) => v > 0).sort(([a], [b]) => a.localeCompare(b))
    if (values.length) clean[file] = Object.fromEntries(values)
  }
  mkdirSync(dirname(path), { recursive: true })
  writeFileSync(path, JSON.stringify(clean, null, 1) + '\n', 'utf8')
}

export function compare(baseline: Measurements, current: Measurements): Comparison {
  const result: Comparison = { regressions: [], improvements: [] }
  for (const file of Object.keys(current).sort()) {
    const recorded = baseline[file] ?? {}
    for (const name of Object.keys(current[file]).sort()) {
      const value = current[file][name]
      const limit = recorded[name] ?? 0
      if (value > limit) result.regressions.push(`${file}: ${name} = ${value} (recorded ${limit})`)
      else if (value < limit) result.improvements.push(`${file}: ${name} = ${value} (recorded ${limit})`)
    }
  }
  for (const file of Object.keys(baseline).sort()) {
    for (const name of Object.keys(baseline[file]).sort()) {
      if (current[file]?.[name] === undefined) {
        result.improvements.push(`${file}: ${name} = 0 (recorded ${baseline[file][name]})`)
      }
    }
  }
  return result
}

/** The baseline with every value lowered to today's, never raised. */
export function shrink(baseline: Measurements, current: Measurements): Measurements {
  const out: Measurements = {}
  for (const [file, values] of Object.entries(baseline)) {
    const now = current[file] ?? {}
    const kept: Record<string, number> = {}
    for (const [name, limit] of Object.entries(values)) {
      if (now[name] !== undefined) kept[name] = Math.min(limit, now[name])
    }
    if (Object.keys(kept).length) out[file] = kept
  }
  return out
}

export function totals(data: Measurements): Map<string, number> {
  const total = new Map<string, number>()
  for (const values of Object.values(data)) {
    for (const [name, v] of Object.entries(values)) total.set(name, (total.get(name) ?? 0) + v)
  }
  return total
}

/** Measurement names whose total over all paths grew. */
export function growth(baseline: Measurements, current: Measurements): string[] {
  const before = totals(baseline)
  const after = totals(current)
  return [...after.keys()].sort()
    .filter(name => (after.get(name) ?? 0) > (before.get(name) ?? 0))
    .map(name => `${name}: ${before.get(name) ?? 0} -> ${after.get(name)}`)
}

export function report(name: string, result: Comparison): number {
  if (result.regressions.length) {
    console.log(`${name}: ${result.regressions.length} new finding(s):`)
    for (const line of result.regressions) console.log(`  ${line}`)
  }
  if (result.improvements.length) {
    console.log(`${name}: ${result.improvements.length} improvement(s); run with --update to lock them in`)
  }
  if (!result.regressions.length && !result.improvements.length) console.log(`${name}: as recorded`)
  return result.regressions.length ? 1 : 0
}

/** Shared command line: check (default), --update, --accept-moves, --init. */
export function main(name: string, baselinePath: string, measure: () => Measurements,
  argv: readonly string[] = process.argv.slice(2)): number {
  const flag = argv[0] ?? ''
  if (!['', '--update', '--accept-moves', '--init'].includes(flag) || argv.length > 1) {
    console.log(`usage: ${name} [--update | --accept-moves | --init]`)
    return 2
  }
  if (flag === '--init') {
    if (existsSync(baselinePath)) {
      console.log(`${name}: the baseline exists; use --update or --accept-moves`)
      return 1
    }
    save(baselinePath, measure())
    console.log(`${name}: baseline recorded`)
    return 0
  }
  const baseline = load(baselinePath)
  const current = measure()
  if (flag === '--update') {
    save(baselinePath, shrink(baseline, current))
    console.log(`${name}: baseline lowered where the code improved`)
    return 0
  }
  if (flag === '--accept-moves') {
    const grown = growth(baseline, current)
    if (grown.length) {
      console.log(`${name}: refused, totals grew:\n  ${grown.join('\n  ')}`)
      return 1
    }
    save(baselinePath, current)
    console.log(`${name}: baseline re-recorded (no total grew)`)
    return 0
  }
  return report(name, compare(baseline, current))
}
