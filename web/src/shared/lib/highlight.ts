/* Colours for code (veil's `chat/highlight.ts`): highlight.js with only the
   grammars `code-language.ts` names, each loaded the first time a file needs
   it, the engine too, so none of it weighs on the app until then.

   Text from a machine is data. highlight.js gives markup, which is never put
   into the page: its output only ever has `<span class="hljs-…">`, `</span>`
   and escaped text, and that is read here into lines of plain runs, each
   with the names of the scopes it is in. React draws them as text; anything
   else in the markup stays text. */
import type { HLJSApi, LanguageFn } from 'highlight.js'

import type { LanguageId } from './code-language'

/** A run of text and the scopes it sits in, outermost first
 *  (`['function', 'title']`). */
export type Run = { text: string; scopes: string[] }

/** Past this many characters the rest of a text stays plain: colouring
 *  megabytes would hold the window. */
export const HIGHLIGHT_MAX = 1024 * 1024

type Grammar = { default: LanguageFn }

const GRAMMARS: Record<Exclude<LanguageId, 'log'>, () => Promise<Grammar>> = {
  bash: () => import('highlight.js/lib/languages/bash'),
  c: () => import('highlight.js/lib/languages/c'),
  cpp: () => import('highlight.js/lib/languages/cpp'),
  css: () => import('highlight.js/lib/languages/css'),
  diff: () => import('highlight.js/lib/languages/diff'),
  dockerfile: () => import('highlight.js/lib/languages/dockerfile'),
  go: () => import('highlight.js/lib/languages/go'),
  ini: () => import('highlight.js/lib/languages/ini'),
  java: () => import('highlight.js/lib/languages/java'),
  javascript: () => import('highlight.js/lib/languages/javascript'),
  json: () => import('highlight.js/lib/languages/json'),
  kotlin: () => import('highlight.js/lib/languages/kotlin'),
  makefile: () => import('highlight.js/lib/languages/makefile'),
  markdown: () => import('highlight.js/lib/languages/markdown'),
  php: () => import('highlight.js/lib/languages/php'),
  python: () => import('highlight.js/lib/languages/python'),
  ruby: () => import('highlight.js/lib/languages/ruby'),
  rust: () => import('highlight.js/lib/languages/rust'),
  scss: () => import('highlight.js/lib/languages/scss'),
  sql: () => import('highlight.js/lib/languages/sql'),
  swift: () => import('highlight.js/lib/languages/swift'),
  typescript: () => import('highlight.js/lib/languages/typescript'),
  xml: () => import('highlight.js/lib/languages/xml'),
  yaml: () => import('highlight.js/lib/languages/yaml'),
}

/** Grammars another one hands parts of its text to (a Dockerfile's `RUN`,
 *  HTML's `<script>` and `<style>`); without them those parts stay plain. */
const NEEDS: Partial<Record<LanguageId, LanguageId[]>> = {
  dockerfile: ['bash'],
  xml: ['css', 'javascript'],
}

/** Logs have no grammar of their own in highlight.js: times, levels,
 *  quoted text and numbers. */
const log: LanguageFn = () => ({
  name: 'Log',
  contains: [
    { scope: 'comment', match: /\b\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}:\d{2}(?:[.,]\d+)?(?:Z|[+-]\d{2}:?\d{2})?/ },
    { scope: 'comment', match: /^[A-Z][a-z]{2} [ \d]\d \d{2}:\d{2}:\d{2}/ },
    { scope: 'deletion', match: /\b(?:FATAL|PANIC|EMERG|ALERT|CRIT(?:ICAL)?|ERR(?:OR)?|FAIL(?:ED|URE)?)\b/ },
    { scope: 'symbol', match: /\bWARN(?:ING)?\b/ },
    { scope: 'addition', match: /\b(?:INFO|NOTICE|OK)\b/ },
    { scope: 'comment', match: /\b(?:DEBUG|TRACE)\b/ },
    { scope: 'string', begin: /"/, end: /"|$/ },
    { scope: 'number', match: /\b\d+(?:\.\d+)*\b/ },
  ],
})

let engine: Promise<HLJSApi> | null = null
const loading = new Map<LanguageId, Promise<void>>()

function core(): Promise<HLJSApi> {
  engine ??= import('highlight.js/lib/core').then(m => m.default)
  return engine
}

function register(id: LanguageId): Promise<void> {
  let got = loading.get(id)
  if (!got) {
    got = (async () => {
      const hljs = await core()
      const fn = id === 'log' ? log : (await GRAMMARS[id]()).default
      hljs.registerLanguage(id, fn)
      await Promise.all((NEEDS[id] ?? []).map(register))
    })()
    // A chunk that did not load is tried again next time.
    got.catch(() => loading.delete(id))
    loading.set(id, got)
  }
  return got
}

/** The engine with `id` and what it needs registered. */
export async function highlighter(id: LanguageId): Promise<HLJSApi> {
  await register(id)
  return core()
}

const ENTITIES: Record<string, string> = { '&amp;': '&', '&lt;': '<', '&gt;': '>', '&quot;': '"', '&#x27;': "'", '&#39;': "'" }
const SCOPE = /^hljs-([a-z_-]+)$/

/** highlight.js markup → lines of runs. A tag it never makes is text. */
export function toLines(html: string): Run[][] {
  const lines: Run[][] = [[]]
  const stack: string[][] = []
  // One array per change of the stack: runs in the same scopes share it and
  // join into one.
  let scopes: string[] = []
  const text = (raw: string) => {
    const parts = raw.replace(/&(?:amp|lt|gt|quot|#x27|#39);/g, m => ENTITIES[m] ?? m).split('\n')
    parts.forEach((part, i) => {
      if (i > 0) lines.push([])
      if (!part) return
      const line = lines[lines.length - 1]!
      const last = line.at(-1)
      if (last && last.scopes === scopes) last.text += part
      else line.push({ text: part, scopes })
    })
  }
  for (const m of html.matchAll(/<span class="([^"]*)">|<\/span>|[^<]+|</g)) {
    if (m[1] !== undefined) {
      stack.push(m[1].split(/\s+/).flatMap(c => SCOPE.exec(c)?.[1] ?? []))
      scopes = stack.flat()
    } else if (m[0] === '</span>') {
      stack.pop()
      scopes = stack.flat()
    } else {
      text(m[0])
    }
  }
  return lines
}

/** `code` as coloured lines, or `null` when the engine trips on it: colour
 *  decorates, it never decides whether the text shows. */
export function paint(hljs: HLJSApi, code: string, id: LanguageId): Run[][] | null {
  try {
    return toLines(hljs.highlight(code, { language: id, ignoreIllegals: true }).value)
  } catch {
    return null
  }
}
