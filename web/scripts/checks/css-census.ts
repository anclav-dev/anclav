/* A census of the built CSS, as a ratchet (carried over from veil): how many
   different colours, colour opacities and font sizes the stylesheet holds.
   Every arbitrary value in the markup (`text-[13px]`, `bg-black/[0.035]`)
   becomes one more value here, so these numbers only go down.

   - `unique colours`: distinct colour values (hex, rgb(), oklch(), …,
     color-mix()) in all declarations, custom properties included;
   - `opacity steps`: distinct percentages inside color-mix(), i.e. the
     opacity modifiers in use (`/60`, `/[0.08]`);
   - `font sizes`: distinct `font-size` values;
   - `theme queries`: `prefers-color-scheme` media queries. There is one
     dark look (docs/DESIGN.md §6), so this stays at zero.

   The stylesheet is compiled from source with the Vite plugin's own pieces
   (Tailwind's compiler over `src/main.css`, then Lightning CSS), so the
   census never reads a stale build.

       npm run check:css                 # check
       npm run check:css -- --update     # lock in improvements */
import { readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { compile, optimize } from '@tailwindcss/node'
import { Scanner } from '@tailwindcss/oxide'
import { BASELINE_DIR, WEB_ROOT, main, type Measurements } from './ratchet.ts'

export const BASELINE = join(BASELINE_DIR, 'css-census.json')
export const ENTRY = 'src/main.css'
const MARKUP = ['src']

const COLOUR = /#[0-9a-f]{3,8}\b|\b(?:rgba?|hsla?|oklch|oklab|lab|lch|hwb|color-mix)\((?:[^()]|\((?:[^()]|\([^()]*\))*\))*\)/gi
const PERCENT = /(?<![\w.-])([\d.]+%)/g
const DECLARATION = /(?:^|[{;])\s*(--[\w-]+|[a-z-]+)\s*:([^;{}]*)/g
const THEME_QUERY = /prefers-color-scheme/g

/** The stylesheet the app ships, built from source. */
export async function buildCss(root = WEB_ROOT): Promise<string> {
  const entry = join(root, ENTRY)
  const compiler = await compile(readFileSync(entry, 'utf8'), { base: dirname(entry), onDependency() {} })
  const markup = MARKUP.map(dir => ({ base: join(root, dir), pattern: '**/*', negated: false }))
  const scanner = new Scanner({ sources: [...markup, ...compiler.sources] })
  return optimize(compiler.build(scanner.scan()), { minify: true }).code
}

/** Counts of distinct values in a stylesheet. */
export function census(css: string): Record<string, number> {
  const colours = new Set<string>()
  const steps = new Set<string>()
  const fontSizes = new Set<string>()
  const text = css.replace(/\/\*[\s\S]*?\*\//g, '')
  for (const [, property, raw] of text.matchAll(DECLARATION)) {
    const value = raw.trim().replace(/\s*!important$/, '')
    for (const colour of value.match(COLOUR) ?? []) {
      colours.add(colour.toLowerCase().replace(/\s+/g, ' '))
      if (/^color-mix\(/i.test(colour)) for (const [, step] of colour.matchAll(PERCENT)) steps.add(step)
    }
    if (property === 'font-size') fontSizes.add(value)
  }
  return {
    'unique colours': colours.size,
    'opacity steps': steps.size,
    'font sizes': fontSizes.size,
    'theme queries': text.match(THEME_QUERY)?.length ?? 0,
  }
}

export async function measure(root = WEB_ROOT): Promise<Measurements> {
  return { [ENTRY]: census(await buildCss(root)) }
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  const current = await measure()
  process.exitCode = main('css', BASELINE, () => current)
}
