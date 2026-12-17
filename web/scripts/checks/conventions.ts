/* Conventions that a machine can count, as a ratchet (carried over from
   veil). Source: src/.

   - `exhaustive-deps disable`: a lint-disable comment for
     `react-hooks/exhaustive-deps`. A stale closure waits behind each one; use
     `useEffectEvent` or fix the dependency list.
   - `lint disable`: any other lint-disable comment.
   - `as unknown as`: a double cast that switches the type checker off.
   - `direct storage`: `localStorage`/`sessionStorage` outside
     `src/shared/storage.ts`. Use a typed wrapper there.
   - `direct invoke`: Tauri's `invoke` (or the whole `core` module) imported
     outside `src/shared/api.ts`. The UI reaches the core only through the
     typed `api` module; `isTauri` alone is fine.
   - `emoji`: an emoji in a text the app shows (a string, a template, JSX
     text), flags included. Icons come from the icon set (lucide), words
     from the translations; comments do not count.

       npm run check:conventions                 # check
       npm run check:conventions -- --update     # lock in improvements */
import { readFileSync, readdirSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { parseSync } from '@swc/core'
import { BASELINE_DIR, WEB_ROOT, main, webPath, type Measurements } from './ratchet.ts'

export const BASELINE = join(BASELINE_DIR, 'conventions.json')

/** The one module allowed to touch the browser storage. */
export const STORAGE_MODULE = 'src/shared/storage.ts'
/** The one module allowed to call Tauri commands. */
export const API_MODULE = 'src/shared/api.ts'

const DISABLE = /(?:eslint|oxlint)-disable(?:-next-line|-line)?\b([^\n]*)/g
const DOUBLE_CAST = /\bas\s+unknown\s+as\b/g
const STORAGE_NAMES = new Set(['localStorage', 'sessionStorage'])
/** Pictographs, flags (regional indicators), symbols and dingbats, or the emoji style selector. */
const EMOJI = /[\u{1F000}-\u{1FAFF}\u{2600}-\u{27BF}\u{2B00}-\u{2BFF}]|\u{FE0F}/u
const TEXT_NODES = new Set(['StringLiteral', 'JSXText'])

type Node = { type?: string; value?: unknown; [key: string]: unknown }

function files(dir: string): string[] {
  const out: string[] = []
  const walk = (at: string) => {
    for (const name of readdirSync(at).sort()) {
      const full = join(at, name)
      if (statSync(full).isDirectory()) walk(full)
      else if (/\.tsx?$/.test(name) && !name.endsWith('.d.ts')) out.push(full)
    }
  }
  walk(dir)
  return out
}

/** Calls `visit` on every AST node. */
function walk(node: unknown, visit: (n: Node) => void): void {
  if (Array.isArray(node)) {
    for (const item of node) walk(item, visit)
    return
  }
  if (!node || typeof node !== 'object') return
  const n = node as Node
  visit(n)
  for (const [key, value] of Object.entries(n)) {
    if (key !== 'span' && value && typeof value === 'object') walk(value, visit)
  }
}

export function measureSource(path: string, text: string): Record<string, number> {
  const found: Record<string, number> = {}
  const add = (name: string, n = 1) => {
    if (n) found[name] = (found[name] ?? 0) + n
  }
  for (const match of text.matchAll(DISABLE)) {
    add(/react-hooks\/exhaustive-deps/.test(match[1]) ? 'exhaustive-deps disable' : 'lint disable')
  }
  add('as unknown as', text.match(DOUBLE_CAST)?.length ?? 0)
  const module = parseSync(text, { syntax: 'typescript', tsx: path.endsWith('.tsx'), comments: false })
  walk(module, n => {
    const shown = TEXT_NODES.has(String(n.type)) ? n.value : n.type === 'TemplateElement' ? n.cooked ?? n.raw : null
    if (typeof shown === 'string' && EMOJI.test(shown)) add('emoji')
    if (path !== STORAGE_MODULE && n.type === 'Identifier' && STORAGE_NAMES.has(String(n.value))) add('direct storage')
    if (path !== API_MODULE && n.type === 'ImportDeclaration' && String((n.source as Node | undefined)?.value) === '@tauri-apps/api/core') {
      const names = ((n.specifiers as Node[] | undefined) ?? []).map(s => String((s.imported as Node | undefined)?.value ?? (s.local as Node | undefined)?.value))
      if (names.includes('invoke') || names.length === 0) add('direct invoke')
    }
  })
  return found
}

export function measure(root = WEB_ROOT): Measurements {
  const out: Measurements = {}
  for (const path of files(join(root, 'src'))) {
    const rel = webPath(path)
    const found = measureSource(rel, readFileSync(path, 'utf8'))
    if (Object.keys(found).length) out[rel] = found
  }
  return out
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  process.exitCode = main('conventions', BASELINE, () => measure())
}
