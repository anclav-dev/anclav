/* The app's architecture rules, checked on every test run (carried over
   from veil; the rules are in docs/ENGINEERING.md and docs/DESIGN.md).

   Each check measures today's code and compares it with its baseline in
   scripts/checks/baselines/ (none recorded means none allowed). A new finding fails. A fixed finding fails
   too until the baseline is lowered (`npm run check:<name> -- --update`), so
   the recorded debt never has slack in it. */
import assert from 'node:assert/strict'
import { createRequire } from 'node:module'
import { describe, it } from 'node:test'
import * as budgets from '../../scripts/checks/budgets.ts'
import * as conventions from '../../scripts/checks/conventions.ts'
import * as cssCensus from '../../scripts/checks/css-census.ts'
import * as design from '../../scripts/checks/design.ts'
import * as dependencies from '../../scripts/checks/dependencies.ts'
import { compare, growth, load, shrink, type Measurements } from '../../scripts/checks/ratchet.ts'

function holds(name: string, baselinePath: string, current: Measurements): void {
  const result = compare(load(baselinePath), current)
  assert.deepEqual(result.regressions, [],
    `${name}: new findings. Fix them (see docs/DESIGN.md); do not raise the baseline.`)
  assert.deepEqual(result.improvements, [],
    `${name}: the code improved. Lock it in: npm run check:${name} -- --update`)
}

describe('architecture of the app', () => {
  it('keeps the dependency rules (.dependency-cruiser.cjs)', () => {
    holds('deps', dependencies.BASELINE, dependencies.measure())
  })
  it('keeps the size budgets', () => {
    holds('budgets', budgets.BASELINE, budgets.measure())
  })
  it('keeps the conventions', () => {
    holds('conventions', conventions.BASELINE, conventions.measure())
  })
  it('keeps the design rules (docs/DESIGN.md)', () => {
    holds('design', design.BASELINE, design.measure())
  })
  it('keeps the census of the built stylesheet', async () => {
    holds('css', cssCensus.BASELINE, await cssCensus.measure())
  })
  it('records only rules that exist', () => {
    const config = createRequire(import.meta.url)('../../.dependency-cruiser.cjs') as {
      forbidden: { name: string }[]
    }
    const names = new Set(config.forbidden.map(rule => rule.name))
    const recorded = Object.values(load(dependencies.BASELINE)).flatMap(Object.keys)
    assert.deepEqual(recorded.filter(name => !names.has(name)), [])
  })
})

describe('ratchet', () => {
  const before: Measurements = { 'a.ts': { x: 3, y: 1 }, 'b.ts': { x: 2 } }

  it('fails a grown or new measurement and reports a smaller one', () => {
    const result = compare(before, { 'a.ts': { x: 4 }, 'b.ts': { x: 1 }, 'c.ts': { z: 1 } })
    assert.deepEqual(result.regressions, ['a.ts: x = 4 (recorded 3)', 'c.ts: z = 1 (recorded 0)'])
    assert.deepEqual(result.improvements,
      ['b.ts: x = 1 (recorded 2)', 'a.ts: y = 0 (recorded 1)'])
  })
  it('lowers values on update and never raises or adds one', () => {
    assert.deepEqual(shrink(before, { 'a.ts': { x: 9, y: 0 }, 'c.ts': { z: 1 } }), { 'a.ts': { x: 3, y: 0 } })
  })
  it('accepts a move only when no total grows', () => {
    assert.deepEqual(growth(before, { 'c.ts': { x: 5, y: 1 } }), [])
    assert.deepEqual(growth(before, { 'c.ts': { x: 6 } }), ['x: 5 -> 6'])
  })
})

describe('size budgets', () => {
  const lines = (n: number) => Array.from({ length: n }, (_, i) => `  const v${i} = ${i}`).join('\n')

  it('measures a component and its callbacks by name', () => {
    const body = lines(budgets.FUNCTION_MAX_LINES)
    const text = `/* a comment first */\nexport function Panel() {\n  useEffect(() => {\n${body}\n  }, [])\n  return null\n}\n`
    const found = budgets.measureSource(text)
    assert.equal(found['function Panel'], budgets.FUNCTION_MAX_LINES + 5)
    assert.equal(found['function Panel > useEffect(…)'], budgets.FUNCTION_MAX_LINES + 2)
  })
  it('names arrow functions by their variable and lets a reason extend the limit', () => {
    const body = lines(budgets.FUNCTION_MAX_LINES)
    assert.deepEqual(Object.keys(budgets.measureSource(`const send = async () => {\n${body}\n}\n`)), ['function send'])
    assert.deepEqual(budgets.measureSource(`const send = () => { // budget: one table of cases\n${body}\n}\n`), {})
  })
  it('counts module lines', () => {
    const text = `${lines(budgets.MODULE_MAX_LINES + 1)}\n`
    assert.equal(budgets.measureSource(text, false)['module lines'], budgets.MODULE_MAX_LINES + 1)
  })
})

describe('conventions', () => {
  it('counts lint disables, double casts and direct storage', () => {
    const text = [
      '// eslint-disable-next-line react-hooks/exhaustive-deps',
      '// oxlint-disable-next-line no-console',
      'const a = b as unknown as string',
      'window.localStorage.getItem("k"); sessionStorage.clear()',
      '// localStorage in a comment does not count',
    ].join('\n')
    assert.deepEqual(conventions.measureSource('src/features/x/model.ts', text), {
      'exhaustive-deps disable': 1, 'lint disable': 1, 'as unknown as': 1, 'direct storage': 2,
    })
    assert.deepEqual(conventions.measureSource(conventions.STORAGE_MODULE, 'localStorage.clear()'), {})
  })
  it('counts emoji in what the app shows, never in comments', () => {
    const text = [
      '// «✕» in a comment does not count',
      "const a = 'Germany \u{1F1E9}\u{1F1EA}'",
      'const b = `warn \u26A0`',
      'const c = <span>\u{1F464}</span>',
      "const d = 'plain words'",
    ].join('\n')
    assert.deepEqual(conventions.measureSource('src/features/x/View.tsx', text), { emoji: 3 })
  })
  it('keeps Tauri commands inside the api module', () => {
    const text = "import { invoke } from '@tauri-apps/api/core'"
    assert.deepEqual(conventions.measureSource('src/features/x/model.ts', text), { 'direct invoke': 1 })
    assert.deepEqual(conventions.measureSource(conventions.API_MODULE, text), {})
    assert.deepEqual(conventions.measureSource('src/shared/lib/desktop.ts', "import { isTauri } from '@tauri-apps/api/core'"), {})
  })
})

describe('design rules', () => {
  const app = 'src/features/x/components/Panel.tsx'
  const measure = (text: string, path = app) => design.measureSource(path, text)

  it('counts raw controls outside the shared components, and their missing focus style', () => {
    const text = [
      'export const A = () => <div>',
      '  <button className="focus-visible:ring-2" />',
      '  <button />',
      '  <input type="file" /><input />',
      '  <a href="/x">x</a><a onClick={f}>y</a>',
      '  <div onClick={f} tabIndex={0} />',
      '</div>',
    ].join('\n')
    assert.deepEqual(measure(text), { 'raw control': 4, 'no focus style': 4 })
    assert.deepEqual(measure(text, 'src/shared/ui/button.tsx'), {})
  })
  it('counts off-scale text, spacing, layers and transition-all, and spares the tokens', () => {
    const bad = "const c = 'text-[13px] md:p-[7px] -mt-[2px] z-10 hover:z-[130] transition-all'"
    assert.deepEqual(measure(bad), {
      'arbitrary text size': 1, 'arbitrary spacing': 2, 'z literal': 2, 'transition-all': 1,
    })
    const good = "const c = 'text-2xs p-1.5 z-popup z-1 -z-1 transition-colors text-sm/6 w-1/2 p-(--inset)'"
    assert.deepEqual(measure(good), {})
    assert.deepEqual(measure("const c = 'p-[7px]'", 'src/shared/ui/input.tsx'), {})
  })
  it('counts palette and literal colours, in classes and in values', () => {
    const text = [
      "const a = 'bg-sky-500 text-white hover:bg-[#0d0d0f]'",
      "const b = { boxShadow: '0 1px 2px rgb(0 0 0 / 8%)', color: '#fff' }",
      "const c = 'bg-accent text-muted-foreground bg-tag-1 border-border'",
      "const route = '#settings/models'",
    ].join('\n')
    assert.deepEqual(measure(text), { 'raw colour': 5 })
  })
  it('counts opacity steps off the ladder', () => {
    const text = "const c = 'bg-accent/60 border-foreground/15 hover:bg-foreground/[0.08] opacity-35 opacity-64 bg-(--x)/(--y) text-xs/4'"
    assert.deepEqual(measure(text), { 'opacity step': 3 })
  })
  it('counts shapes off the scale (docs/DESIGN.md §5)', () => {
    const bad = "const c = 'rounded-3xl rounded-[5px] before:rounded-t-[calc(var(--radius-lg)-1px)] rounded-(--x) rounded-full shadow-xs/5 hover:shadow-lg inset-shadow-2xs border-border/50 ring-1 ring-border/60'"
    assert.deepEqual(measure(bad), {
      'radius off scale': 4, 'rounded-full': 1, 'shadow': 3, 'border opacity': 1, 'ring as border': 1,
    })
    const good = "const c = 'rounded-xs rounded-sm rounded-md rounded-lg rounded-xl rounded-2xl rounded-[inherit] shadow-none shadow-popup shadow-dialog border-border border-border/60 ring-2 ring-ring hairline'"
    assert.deepEqual(measure(good), {})
    assert.deepEqual(measure("const c = 'size-1.5 rounded-full'", 'src/shared/ui/dot.tsx'), {})
  })
  it('counts dark: and light: variants: there is one look', () => {
    assert.deepEqual(measure("const c = 'dark:bg-accent md:light:text-foreground'"), { 'theme variant': 2 })
  })
  it('reads the utility behind variants and the important mark', () => {
    assert.equal(design.utility('md:data-[state=open]:hover:!bg-x/50'), 'bg-x/50')
    assert.equal(design.utility('[&_svg]:size-4'), 'size-4')
  })
})

describe('census of the built stylesheet', () => {
  it('counts distinct colours, colour opacities and font sizes', () => {
    const css = [
      '.a{color:#fff;background:color-mix(in oklab,var(--x)60%,transparent)}',
      '.b{color:#FFF;font-size:.75rem;--y:oklch(50% .1 20)}',
      '.c{border-color:color-mix(in oklab,var(--x) 15%,transparent);font-size:.75rem}',
      '@media (min-width:40rem){.d{font-size:1rem!important}}',
    ].join('')
    assert.deepEqual(cssCensus.census(css), { 'unique colours': 4, 'opacity steps': 2, 'font sizes': 2, 'theme queries': 0 })
  })
})
