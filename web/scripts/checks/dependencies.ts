/* Dependency rules of the app, as a ratchet (carried over from veil).

   dependency-cruiser checks the rules in `.dependency-cruiser.cjs`; this
   script counts the violations per importing file and rule and compares the
   counts with scripts/checks/baselines/dependencies.json. A new violation
   fails; a fixed one is locked in with `--update`.

       npm run check:deps                 # check
       npm run check:deps -- --update     # lock in fixed violations
       npx depcruise src                  # the raw report, with explanations */
import { execFileSync } from 'node:child_process'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { BASELINE_DIR, WEB_ROOT, main, type Measurements } from './ratchet.ts'

export const BASELINE = join(BASELINE_DIR, 'dependencies.json')
/** What is cruised: the app sources. */
const SCOPE = ['src']
const CLI = join(WEB_ROOT, 'node_modules', 'dependency-cruiser', 'bin', 'dependency-cruiser.mjs')

type Violation = { from: string; to: string; rule: { name: string } }
type CruiseResult = { summary: { violations: Violation[] } }

export function violations(): Violation[] {
  // dependency-cruiser exits non-zero when it finds errors; the JSON report
  // is complete either way.
  let out: string
  try {
    out = execFileSync(process.execPath, [CLI, '--output-type', 'json', ...SCOPE],
      { cwd: WEB_ROOT, encoding: 'utf8', maxBuffer: 256 * 1024 * 1024 })
  } catch (error) {
    const stdout = (error as { stdout?: unknown }).stdout
    if (typeof stdout !== 'string' || !stdout.trim().startsWith('{')) throw error
    out = stdout
  }
  return (JSON.parse(out) as CruiseResult).summary.violations
}

export function measure(): Measurements {
  const found: Measurements = {}
  for (const v of violations()) {
    const file = (found[v.from] ??= {})
    file[v.rule.name] = (file[v.rule.name] ?? 0) + 1
  }
  return found
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  process.exitCode = main('dependencies', BASELINE, measure)
}
