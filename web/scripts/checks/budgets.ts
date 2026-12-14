/* Size budgets for the app sources (src/): modules and functions (carried
   over from veil; the module limit is the project-wide 400 lines,
   docs/ENGINEERING.md).

   - a module has at most MODULE_MAX_LINES lines;
   - a function (component, hook, callback, method) has at most
     FUNCTION_MAX_LINES lines. A `// budget: <reason>` comment on the line
     where it starts allows up to FUNCTION_HARD_MAX_LINES; nothing goes past
     the hard limit.

   Today's oversized items are recorded in
   scripts/checks/baselines/budgets.json with their size; a recorded item
   may only shrink, a new oversized item fails.

       npm run check:budgets                 # check
       npm run check:budgets -- --update     # lock in shrinkage

   Functions are named by where they sit, not by line: `Chat`, `Chat >
   send`, `Chat > useEffect(…)` for an anonymous callback passed to
   `useEffect`. The same name twice in a file keeps the longest. */
import { readFileSync, readdirSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { parseSync } from '@swc/core'
import { BASELINE_DIR, WEB_ROOT, main, webPath, type Measurements } from './ratchet.ts'

export const BASELINE = join(BASELINE_DIR, 'budgets.json')
export const MODULE_MAX_LINES = 400
export const FUNCTION_MAX_LINES = 120
export const FUNCTION_HARD_MAX_LINES = 200
const SCOPE = ['src']
const WAIVER = /\/\/\s*budget:\s*\S/

const FUNCTION_TYPES = new Set([
  'FunctionDeclaration', 'FunctionExpression', 'ArrowFunctionExpression',
  'ClassMethod', 'PrivateMethod', 'Constructor', 'MethodProperty', 'GetterProperty', 'SetterProperty',
])

type Node = { type?: string; span?: { start: number; end: number }; [key: string]: unknown }

export function sourceFiles(root = WEB_ROOT): string[] {
  const out: string[] = []
  const walk = (dir: string) => {
    for (const name of readdirSync(dir).sort()) {
      const full = join(dir, name)
      if (statSync(full).isDirectory()) {
        if (name !== 'node_modules' && name !== 'public') walk(full)
      } else if (/\.tsx?$/.test(name) && !name.endsWith('.d.ts')) {
        out.push(full)
      }
    }
  }
  for (const dir of SCOPE) walk(join(root, dir))
  return out
}

function identifierName(node: unknown): string {
  const n = node as Node | undefined
  if (!n) return ''
  if (n.type === 'Identifier' || n.type === 'PrivateName') return String((n as { value?: unknown }).value ?? '')
  if (n.type === 'StringLiteral') return String((n as { value?: unknown }).value ?? '')
  if (n.type === 'Computed') return '[computed]'
  return ''
}

/** The name a function gets from its own identifier, its key, or the call it is passed to. */
function functionName(node: Node, parent: Node | undefined, parentKey: string): string {
  const own = identifierName(node.identifier) || identifierName(node.key)
  if (own) return own
  if (!parent) return '(anonymous)'
  if (parent.type === 'VariableDeclarator') return identifierName(parent.id) || '(anonymous)'
  if (parent.type === 'KeyValueProperty' || parent.type === 'ClassProperty') return identifierName(parent.key) || '(anonymous)'
  if (parent.type === 'AssignmentExpression') return identifierName((parent.left as Node | undefined)) || '(anonymous)'
  if (parent.type === 'ExportDefaultDeclaration' || parent.type === 'ExportDefaultExpression') return 'default'
  if (parentKey === 'arguments') return `${calleeName(parent)}(…)`
  return '(anonymous)'
}

function calleeName(call: Node): string {
  const callee = call.callee as Node | undefined
  if (!callee) return 'call'
  if (callee.type === 'MemberExpression') return identifierName(callee.property) || 'call'
  return identifierName(callee) || 'call'
}

/** 1-based line of a 1-based byte position. */
function lineOf(lineStarts: number[], bytePos: number): number {
  const offset = bytePos - 1
  let lo = 0
  let hi = lineStarts.length - 1
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1
    if (lineStarts[mid] <= offset) lo = mid
    else hi = mid - 1
  }
  return lo + 1
}

export function measureSource(text: string, tsx = true): Record<string, number> {
  const lines = text.split('\n')
  const found: Record<string, number> = {}
  const lineCount = text.endsWith('\n') ? lines.length - 1 : lines.length
  if (lineCount > MODULE_MAX_LINES) found['module lines'] = lineCount

  const bytes = Buffer.from(text, 'utf8')
  const lineStarts = [0]
  for (let i = 0; i < bytes.length; i++) if (bytes[i] === 0x0a) lineStarts.push(i + 1)
  const module = parseSync(text, { syntax: 'typescript', tsx, comments: false }) as unknown as Node
  // swc numbers bytes from the module's own start; a file that opens with a
  // comment starts its module span after it, so the base comes from the text.
  const base = (module.span?.start ?? 1) - firstCodeByte(text)

  const visit = (node: unknown, prefix: string, parent: Node | undefined, parentKey: string) => {
    if (Array.isArray(node)) {
      for (const item of node) visit(item, prefix, parent, parentKey)
      return
    }
    if (!node || typeof node !== 'object') return
    const n = node as Node
    let inner = prefix
    if (n.type && FUNCTION_TYPES.has(n.type) && n.span) {
      const name = prefix ? `${prefix} > ${functionName(n, parent, parentKey)}` : functionName(n, parent, parentKey)
      const first = lineOf(lineStarts, n.span.start - base + 1)
      const last = lineOf(lineStarts, n.span.end - base)
      const length = last - first + 1
      const limit = WAIVER.test(lines[first - 1] ?? '') ? FUNCTION_HARD_MAX_LINES : FUNCTION_MAX_LINES
      if (length > limit) {
        const key = `function ${name}`
        found[key] = Math.max(found[key] ?? 0, length)
      }
      inner = name
    }
    for (const [key, value] of Object.entries(n)) {
      if (key === 'span' || key === 'type') continue
      if (value && typeof value === 'object') visit(value, inner, n.type ? n : parent, n.type ? key : parentKey)
    }
  }
  visit(module, '', undefined, '')
  return found
}

/** 0-based byte offset of the first code token: after a shebang, whitespace and comments. */
function firstCodeByte(text: string): number {
  const match = /^(?:#![^\n]*\n)?(?:\s+|\/\/[^\n]*|\/\*[\s\S]*?\*\/)*/.exec(text)
  return Buffer.byteLength(text.slice(0, match ? match[0].length : 0), 'utf8')
}

export function measure(root = WEB_ROOT): Measurements {
  const out: Measurements = {}
  for (const path of sourceFiles(root)) {
    const found = measureSource(readFileSync(path, 'utf8'), path.endsWith('.tsx'))
    if (Object.keys(found).length) out[webPath(path)] = found
  }
  return out
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  process.exitCode = main('budgets', BASELINE, () => measure())
}
