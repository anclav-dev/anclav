/* The app has one look — the dark one — and no way to change it (carried
   over from veil): no light palette, no theme switch, no remembered theme. The page asks the browser
   for dark native controls and scrollbars whatever the system theme. */
import { strict as assert } from 'node:assert'
import { readFileSync, readdirSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { describe, it } from 'node:test'
import { STORAGE_KEYS } from '../../src/shared/storage.ts'

const WEB = new URL('../..', import.meta.url).pathname

function files(dir: string, ext: RegExp): string[] {
  const out: string[] = []
  for (const name of readdirSync(dir)) {
    const path = join(dir, name)
    if (statSync(path).isDirectory()) out.push(...files(path, ext))
    else if (ext.test(name)) out.push(path)
  }
  return out
}

const read = (path: string) => readFileSync(path, 'utf8')
const rel = (path: string) => path.slice(WEB.length)
const css = files(join(WEB, 'src'), /\.css$/)
const code = files(join(WEB, 'src'), /\.tsx?$/).filter(p => !p.includes('/i18n/ru'))
const pages = ['index.html'].map(p => join(WEB, p))

describe('one dark look', () => {
  it('the styles have no light branch', () => {
    const branch = /@variant\s+(dark|light)\b|@custom-variant\s+(dark|light)\b|prefers-color-scheme|\.dark\b|\.light\b|data-theme/
    for (const path of [...css, ...pages]) assert.doesNotMatch(read(path), branch, rel(path))
  })

  it('components carry no dark:/light: class variants', () => {
    const variant = /(^|[\s"'`])(dark|light|not-dark|not-light):\S/m
    for (const path of code) assert.doesNotMatch(read(path), variant, rel(path))
  })

  it('there is no theme choice to remember', () => {
    assert.ok(!('theme' in STORAGE_KEYS))
    for (const path of code) assert.ok(!read(path).includes('anclav.theme'), rel(path))
  })

  it('native controls and scrollbars are dark whatever the system theme', () => {
    assert.match(read(join(WEB, 'src/styles/t3.css')), /color-scheme: dark;/)
  })
})
