/* House rules of the sources that break quietly: text is English and
   non-English translations live only in their catalogs, which must stay
   complete and in parity; icons keep the plain colour, except those that
   report a problem. */
import { strict as assert } from 'node:assert'
import { readFileSync, readdirSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { describe, it } from 'node:test'

const WEB = new URL('..', import.meta.url).pathname
const SRC = join(WEB, 'src')
const files = (dir: string): string[] => readdirSync(dir).flatMap(name => {
  const path = join(dir, name)
  return statSync(path).isDirectory() ? files(path) : /\.(tsx?|css)$/.test(name) ? [path] : []
})
const rel = (path: string) => path.slice(SRC.length + 1)
const read = (path: string) => readFileSync(path, 'utf8')
const ALL = files(SRC)
const NON_EN_LOCALES = ['ru', 'zh', 'ja', 'ko', 'es'] as const
/** Non-English translation catalogs: `<lang>.ts` and their parts in `<lang>/`. */
const isCatalog = (path: string) =>
  NON_EN_LOCALES.some(lang => path === `shared/i18n/${lang}.ts` || path.startsWith(`shared/i18n/${lang}/`))

const placeholders = (text: string): string[] =>
  [...new Set([...text.matchAll(/\{(\w+)\}/g)].map(m => m[1]))].sort()

async function loadAllCatalogs(): Promise<Record<(typeof NON_EN_LOCALES)[number], Record<string, string>>> {
  const [{ ru }, { zh }, { ja }, { ko }, { es }] = await Promise.all([
    import('../src/shared/i18n/ru.ts'),
    import('../src/shared/i18n/zh.ts'),
    import('../src/shared/i18n/ja.ts'),
    import('../src/shared/i18n/ko.ts'),
    import('../src/shared/i18n/es.ts'),
  ])
  return { ru, zh, ja, ko, es }
}

describe('words', () => {
  it('keeps Russian in its catalog only', () => {
    const cyrillic = /[А-Яа-яЁё]/
    const found = ALL.filter(path => !isCatalog(rel(path)))
      .flatMap(path => read(path).split('\n').map((line, i) => ({ path, line, i })))
      // The language's own name in the language list is written in it.
      .filter(({ line }) => cyrillic.test(line) && !line.includes("label: 'Русский'"))
      .map(({ path, i }) => `${rel(path)}:${i + 1}`)
    assert.deepEqual(found, [])
  })

  it('has a complete, clean entry in every non-English catalog', async () => {
    const catalogs = await loadAllCatalogs()
    const STR = String.raw`('(?:[^'\\]|\\.)*'|"(?:[^"\\]|\\.)*")`
    const single = new RegExp(String.raw`\bt\(\s*${STR}(?:\s*,\s*(?:undefined|\{[^)]*?\}|[\w.]+))?(?:\s*,\s*${STR})?`, 'g')
    const plural = new RegExp(String.raw`\btn\(\s*[^,]+,\s*\{\s*one:\s*${STR}\s*,\s*other:\s*${STR}\s*\}`, 'g')
    const text = (quoted: string) => (quoted.startsWith("'") ? quoted.slice(1, -1).replaceAll("\\'", "'") : JSON.parse(quoted) as string)
    const usedKeys = new Set<string>()
    for (const path of ALL.filter(p => /\.tsx?$/.test(p) && !p.includes('/features/gallery/') && !isCatalog(rel(p)))) {
      const source = read(path)
      for (const m of source.matchAll(single)) {
        usedKeys.add(text(m[1]) + (m[2] ? `\u0004${text(m[2])}` : ''))
      }
      for (const m of source.matchAll(plural)) {
        usedKeys.add(`${text(m[1])}|${text(m[2])}`)
      }
    }

    const englishBrandLeaks = [...usedKeys].filter(k => k.includes('Anclav'))
    assert.deepEqual(englishBrandLeaks, [], 'en: uppercase Anclav leaks')

    const ruKeys = new Set(Object.keys(catalogs.ru))
    for (const lang of NON_EN_LOCALES) {
      const catalog = catalogs[lang]
      const missingUsed = [...usedKeys].filter(k => !(k in catalog))
      assert.deepEqual(missingUsed, [], `${lang}: missing UI keys`)

      const keys = new Set(Object.keys(catalog))
      const missingFromRu = [...ruKeys].filter(k => !keys.has(k))
      const extraOverRu = [...keys].filter(k => !ruKeys.has(k))
      assert.deepEqual(missingFromRu, [], `${lang}: missing keys compared to ru`)
      assert.deepEqual(extraOverRu, [], `${lang}: extra keys compared to ru`)

      const emptyValues: string[] = []
      const brandLeaks: string[] = []
      const placeholderMismatches: string[] = []
      for (const [key, value] of Object.entries(catalog)) {
        if (value.trim().length === 0) emptyValues.push(key)
        if (value.includes('Anclav')) brandLeaks.push(`${key} -> ${value}`)
        const expected = placeholders(key).join(',')
        const actual = placeholders(value).join(',')
        if (actual !== expected) placeholderMismatches.push(`${key}: expected {${expected}}, got {${actual}}`)
      }
      assert.deepEqual(emptyValues, [], `${lang}: empty translation values`)
      assert.deepEqual(brandLeaks, [], `${lang}: uppercase Anclav leaks`)
      assert.deepEqual(placeholderMismatches, [], `${lang}: placeholder mismatches`)
    }
  })
})

describe('icons', () => {
  it('keep the plain colour; only a warning or an error colours one', () => {
    const COLOR = /text-(?:(?:success|info|primary)(?:-foreground)?)(?![\w-])/
    const TAG = /<(?:[A-Z]\w*)?(?:Icon|Mark)\b(?:[^<>]|=>)*?\/?>/gs
    const bad = ALL.filter(path => path.endsWith('.tsx')).flatMap(path =>
      [...read(path).matchAll(TAG)].filter(m => COLOR.test(m[0])).map(m => `${rel(path)}: ${m[0].slice(0, 80)}`))
    assert.deepEqual(bad, [])
  })
})
