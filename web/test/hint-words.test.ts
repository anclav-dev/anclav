/* The words of the hover hints (`shared/ui/hint.tsx`, docs/DESIGN.md §15):
   every hint the sources give exists in all six languages, with the same
   placeholders, and stays one short line. */
import { strict as assert } from 'node:assert'
import { readFileSync, readdirSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { describe, it } from 'node:test'

const SRC = join(new URL('..', import.meta.url).pathname, 'src')
const files = (dir: string): string[] => readdirSync(dir).flatMap(name => {
  const path = join(dir, name)
  return statSync(path).isDirectory() ? files(path) : /\.tsx?$/.test(name) ? [path] : []
})
const placeholders = (text: string) => [...text.matchAll(/\{(\w+)\}/g)].map(m => m[1]).sort().join(',')

/** The props and fields that carry a hint's words. */
const HINT_SLOT = String.raw`(?:hint|text|tip|disabledHint|titleDetail|closeTitle|closeHint|toneHint)`
const QUOTED = String.raw`'((?:[^'\\]|\\.)*)'`
const SLOT_T = new RegExp(String.raw`\b${HINT_SLOT}\s*[:=]\s*\{?\s*(?:[^?\n]*\?\s*)?t\(\s*${QUOTED}`, 'g')
const TERNARY_T = new RegExp(String.raw`\b${HINT_SLOT}=\{[^}\n]*?:\s*t\(\s*${QUOTED}`, 'g')

function hintKeysInSources(): Set<string> {
  const keys = new Set<string>()
  for (const path of files(SRC)) {
    if (path.includes('/shared/i18n/') || path.includes('/features/gallery/')) continue
    const source = readFileSync(path, 'utf8')
    for (const re of [SLOT_T, TERNARY_T]) {
      for (const m of source.matchAll(re)) keys.add(m[1].replaceAll("\\'", "'"))
    }
  }
  return keys
}

describe('hover hint words', async () => {
  const [{ ru }, { zh }, { ja }, { ko }, { es }, { ruHints }, { zhHints }, { jaHints }, { koHints }, { esHints }] = await Promise.all([
    import('../src/shared/i18n/ru.ts'), import('../src/shared/i18n/zh.ts'), import('../src/shared/i18n/ja.ts'),
    import('../src/shared/i18n/ko.ts'), import('../src/shared/i18n/es.ts'),
    import('../src/shared/i18n/ru/hints.ts'), import('../src/shared/i18n/zh/hints.ts'), import('../src/shared/i18n/ja/hints.ts'),
    import('../src/shared/i18n/ko/hints.ts'), import('../src/shared/i18n/es/hints.ts'),
  ])
  const catalogs = { ru, zh, ja, ko, es }

  it('finds the hints the sources give', () => {
    const keys = hintKeysInSources()
    assert.ok(keys.size > 150, `only ${keys.size} hints found: the scan lost them`)
    assert.ok(keys.has('Turn this machine off'))
    assert.ok(keys.has('Ask it to close; it can save its work first'))
  })

  it('has every hint of the sources in all six languages', () => {
    const keys = [...hintKeysInSources()]
    for (const [lang, catalog] of Object.entries(catalogs)) {
      assert.deepEqual(keys.filter(k => !(k in catalog)), [], `${lang}: hints with no translation`)
    }
  })

  it('keeps the hint catalogs in step, with the same placeholders', () => {
    const base = Object.keys(ruHints).sort()
    for (const [lang, part] of Object.entries({ zh: zhHints, ja: jaHints, ko: koHints, es: esHints })) {
      assert.deepEqual(Object.keys(part).sort(), base, `${lang}: hint keys differ from ru`)
      for (const [key, value] of Object.entries(part)) {
        assert.equal(placeholders(value), placeholders(key), `${lang}: ${key}`)
        assert.ok(value.trim(), `${lang}: empty ${key}`)
      }
    }
  })

  it('keeps every hint one short line', () => {
    const long = Object.keys(ruHints).filter(key => key.length > 85 || key.includes('\n'))
    assert.deepEqual(long, [])
  })
})
