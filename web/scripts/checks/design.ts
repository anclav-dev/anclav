/* The app's design rules (docs/DESIGN.md) that a machine can count, as a
   ratchet (carried over from veil). Source: src/, every string a class list
   can live in.

   - `raw control`: a `<button>`, `<input>` (not `type="file"`/`"hidden"`),
     `<select>`, `<textarea>`, or an `<a>` with `onClick` or without `href`,
     outside the shared components (`src/shared/ui`).
     Use `Button`, `IconButton`, `InlineButton`, `Input`, `Select`,
     `MenuItem`, `ListRow`, `ListRowButton`, `SidebarMenuButton`.
   - `no focus style`: such a raw control, or an element with `onClick` and
     `tabIndex`, whose classes have no `focus-visible:` style. The shared
     components carry the focus ring.
   - `arbitrary text size`: `text-[13px]`, `text-[0.6875rem]`, `text-[.9em]`.
     Use `text-3xs`, `text-2xs`, `text-xs`, `text-sm`, `text-base`, `text-2xl`.
   - `arbitrary spacing`: `p-[7px]`, `gap-[3px]`, `-mt-[2px]` outside the
     shared components. Use the 4 px steps (`p-1.5`, `gap-0.5`).
   - `raw colour`: a Tailwind palette colour (`bg-sky-500`, `text-white`), a
     colour literal in a class (`bg-[#0d0d0f]`) or in a string (`'#fff'`,
     `rgb(0 0 0 / 8%)`). Use the semantic tokens (`foreground`, `border`,
     `accent`, …) and `tag-1…8` for categorical colours. Brand logos keep
     their own colours, only in the file that draws them (`BRAND_FILES`);
     the terminal's colour themes (the colours programs in the shell paint
     with) are data in one file (`TERMINAL_THEMES`), the colours code is
     painted with are in one file (`SYNTAX_THEME`), and the appearance
     palette math and swatches live in one file (`APPEARANCE_COLOURS`).
   - `opacity step`: a colour modifier or `opacity-*` off the ladder
     (4 8 16 24 32 40 48 50 60 64 70 80 90; and 0, 100 for `opacity-*`).
   - `z literal`: `z-10`, `z-[130]`, `zIndex: 5`. Use the layers `z-raised` …
     `z-gate`; `z-0`, `z-1`, `-z-1` stay for order inside an `isolate` box.
   - `transition-all`: animate named properties (`transition-colors`,
     `transition-[opacity,transform]`).
   - `radius off scale`: `rounded-3xl` or an arbitrary radius
     (`rounded-[5px]`, `rounded-t-[calc(var(--radius-lg)-1px)]`,
     `rounded-(--x)`); `rounded-[inherit]` is fine. The scale is
     docs/DESIGN.md §5.
   - `theme variant`: a `dark:` or `light:` class variant. There is one look
     (docs/DESIGN.md §6); no colour depends on a theme.
   - `rounded-full`: outside the files that draw dots, avatars, progress bars
     and scrollbar thumbs (`ROUND_FILES`).
   - `shadow`: a shadow utility other than `shadow-none`, `shadow-popup`
     (menus, popovers, tooltips, toasts) and `shadow-dialog`; cards, panels
     and controls have none.
   - `border opacity`: `border-border/N` other than `/60`.
   - `ring as border`: `ring-border` — a ring drawn as a border; use `border`
     (or the `hairline` ring).

       npm run check:design                 # check
       npm run check:design -- --update     # lock in improvements */
import { readFileSync, readdirSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { parseSync } from '@swc/core'
import { BASELINE_DIR, WEB_ROOT, compare, load, main, webPath, type Measurements } from './ratchet.ts'

export const BASELINE = join(BASELINE_DIR, 'design.json')

/** The shared components: the only place raw controls and arbitrary spacing belong. */
export const PRIMITIVES = /^src\/shared\/ui\//
/** The only files where `rounded-full` belongs: dots, avatars, progress
 *  bars, skeletons of those, switches, and the scrollbar thumb. */
export const ROUND_FILES = /^src\/shared\/ui\/(?:dot|skeleton|scroll-area|progress|switch)\.tsx$/
/** The files that draw provider and tool logos in their brand colours. */
export const BRAND_FILES = /^src\/shared\/ui\/(?:harness-icon|store-icons)\.tsx$/
/** The terminal's colour themes: the sixteen ANSI colours are data. */
export const TERMINAL_THEMES = /^src\/features\/terminal\/themes\.ts$/
/** The colours code is painted with: a grammar's kinds of words are data. */
export const SYNTAX_THEME = /^src\/shared\/(?:ui\/syntax-theme|code-themes)\.ts$/
/** Appearance colour defaults, presets, swatches and palette math are data. */
export const APPEARANCE_COLOURS = /^src\/shared\/color-math\.ts$/

/** What to use instead, printed under a failing measurement. */
export const HINTS: Record<string, string> = {
  'raw control': 'use Button, IconButton, InlineButton, Input, Select, MenuItem, ListRow, ListRowButton or SidebarMenuButton from src/shared/ui',
  'no focus style': 'use a shared component, or add the focus ring: focus-visible:ring-2 focus-visible:ring-ring',
  'arbitrary text size': 'use text-3xs, text-2xs, text-xs, text-sm, text-base or text-2xl',
  'arbitrary spacing': 'use the 4 px spacing steps (p-1.5, gap-0.5, …)',
  'raw colour': 'use a semantic colour token (foreground, muted-foreground, border, accent, …) or tag-1…8',
  'opacity step': 'use a ladder step: /4 /8 /16 /24 /32 /40 /48 /50 /60 /64 /70 /80 /90',
  'z literal': 'use a layer: z-raised, z-sticky, z-sidebar, z-sheet, z-dialog, z-toast, z-popup, z-tooltip, z-gate',
  'transition-all': 'name the animated properties: transition-colors, transition-opacity, transition-[opacity,transform]',
  'radius off scale': 'use rounded-xs, -sm, -md, -lg, -xl or -2xl (docs/DESIGN.md §5); rounded-[inherit] for a box that follows its parent',
  'rounded-full': 'use Dot from shared/ui/dot; buttons, chips and fields are square-ish',
  'theme variant': 'drop the dark:/light: variant: there is one dark look, colours come from tokens',
  'shadow': 'drop the shadow (a border or a fill sets a surface apart); shadow-popup for what floats, shadow-dialog for dialogs',
  'border opacity': 'use border-border (controls) or border-border/60 (quiet surfaces, dividers)',
  'ring as border': 'use border border-border/60, or the hairline ring for groups',
}

const OPACITY_LADDER = new Set(['4', '8', '16', '24', '32', '40', '48', '50', '60', '64', '70', '80', '90'])
const PALETTE = 'slate|gray|zinc|neutral|stone|red|orange|amber|yellow|lime|green|emerald|teal|cyan|sky|blue|indigo|violet|purple|fuchsia|pink|rose|black|white'
/** Utilities whose value is a colour (the `/N` after it is an opacity). */
const COLOUR_UTILITY = /^(?:bg|text|border(?:-[xytrblse])?|ring|ring-offset|outline|fill|stroke|from|via|to|decoration|divide|caret|accent|placeholder|shadow|inset-shadow|inset-ring|drop-shadow)-(.+)$/
const PALETTE_VALUE = new RegExp(`^(?:${PALETTE})(?:-\\d{2,3})?(?:/.*)?$`)
const PALETTE_THEME = new RegExp(`--color-(?:${PALETTE})\\b`)
/** Font sizes and other non-colour values that share a colour utility's prefix. */
const NOT_A_COLOUR = /^(?:\d|\[|\(|(?:3xs|2xs|xs|sm|md|base|lg|[2-9]?xl|none|inherit|current|transparent|solid|dashed|dotted|double|hidden|clip|ellipsis|wrap|nowrap|balance|pretty|left|right|center|justify|start|end|offset|inset)(?:\/|$))/
const ARBITRARY_TEXT_SIZE = /^text-\[(?:length:)?-?[\d.]+(?:px|rem|em|%)\]/
const SPACING = /^-?(?:p|px|py|pt|pr|pb|pl|ps|pe|m|mx|my|mt|mr|mb|ml|ms|me|gap|gap-x|gap-y|space-x|space-y)-\[/
const Z_LITERAL = /^-?z-(?:\d+|\[(?!var\()[^\]]+\])$/
const Z_ORDER = new Set(['z-0', 'z-1', '-z-1'])
const RADIUS_OFF_SCALE = /^rounded(?:-[tblrse]{1,2})?-(?:3xl$|\[(?!inherit\])|\()/
const ROUNDED_FULL = /^rounded(?:-[tblrse]{1,2})?-full$/
const SHADOW = /^-?(?:inset-)?shadow(?:-|$)/
const SHADOW_OK = new Set(['shadow-none', 'shadow-popup', 'shadow-dialog', 'shadow-control', 'inset-shadow-none'])
const BORDER_OPACITY = /^border(?:-[xytrblse])?-border\/(.+)$/
const RING_BORDER = /^ring-border(?:\/|$)/
const COLOUR_FUNCTION = /\b(?:rgba?|hsla?|oklch|oklab|lab|lch|hwb)\(/
const HEX = /#[0-9a-fA-F]{3,8}(?![0-9a-zA-Z])/
const WHOLE_COLOUR = /^\s*(?:#[0-9a-fA-F]{3,8}|(?:rgba?|hsla?|oklch|oklab|lab|lch|hwb)\([^)]*\))\s*$/
/** A `dark:` or `light:` variant anywhere in a token's variant chain. */
const THEME_VARIANT = /(?:^|:)(?:dark|light):/
const RAW_TAGS = new Set(['button', 'input', 'select', 'textarea', 'a'])
const QUIET_INPUTS = new Set(['file', 'hidden'])

type Node = { type?: string; value?: unknown; [key: string]: unknown }

function files(dir: string): string[] {
  const out: string[] = []
  const walk = (at: string) => {
    for (const name of readdirSync(at).sort()) {
      const full = join(at, name)
      if (statSync(full).isDirectory()) {
        if (name !== 'node_modules' && name !== 'public') walk(full)
      } else if (/\.tsx?$/.test(name) && !name.endsWith('.d.ts')) {
        out.push(full)
      }
    }
  }
  walk(dir)
  return out
}

/** Calls `visit` on every AST node; `skip` keeps a subtree out. */
function walk(node: unknown, visit: (n: Node) => void, skip: (n: Node) => boolean = () => false): void {
  if (Array.isArray(node)) {
    for (const item of node) walk(item, visit, skip)
    return
  }
  if (!node || typeof node !== 'object') return
  const n = node as Node
  if (skip(n)) return
  visit(n)
  for (const [key, value] of Object.entries(n)) {
    if (key !== 'span' && value && typeof value === 'object') walk(value, visit, skip)
  }
}

const isImport = (n: Node) => n.type === 'ImportDeclaration' || n.type === 'ExportAllDeclaration'
  || (n.type === 'ExportNamedDeclaration' && Boolean(n.source))
  || (n.type === 'CallExpression' && (n.callee as Node | undefined)?.type === 'Import')

/** The text of every string literal and template piece under a node. */
function strings(node: unknown): string[] {
  const out: string[] = []
  walk(node, n => {
    if (n.type === 'StringLiteral') out.push(String(n.value))
    else if (n.type === 'TemplateElement') out.push(String(n.cooked ?? n.raw ?? ''))
  }, isImport)
  return out
}

/** `md:hover:!bg-x/50` -> `bg-x/50`: the utility without its variants and `!`. */
export function utility(token: string): string {
  let depth = 0
  let start = 0
  for (let i = 0; i < token.length; i++) {
    const ch = token[i]
    if (ch === '[' || ch === '(') depth++
    else if (ch === ']' || ch === ')') depth--
    else if (ch === ':' && depth === 0) start = i + 1
  }
  return token.slice(start).replace(/^!|!$/g, '')
}

/** Findings of the class-level rules in one class token. */
export function classFindings(token: string, primitive: boolean, round = false): string[] {
  const found: string[] = []
  const base = utility(token)
  if (!base) return found
  if (RADIUS_OFF_SCALE.test(base)) found.push('radius off scale')
  if (!round && ROUNDED_FULL.test(base)) found.push('rounded-full')
  if (SHADOW.test(base) && !SHADOW_OK.has(base.replace(/^-/, '')) && !/^shadow-(?:\(|\[)?color/.test(base)) found.push('shadow')
  const borderOpacity = BORDER_OPACITY.exec(base)
  if (borderOpacity && borderOpacity[1] !== '60') found.push('border opacity')
  if (RING_BORDER.test(base)) found.push('ring as border')
  if (ARBITRARY_TEXT_SIZE.test(base)) found.push('arbitrary text size')
  if (!primitive && SPACING.test(base)) found.push('arbitrary spacing')
  if (Z_LITERAL.test(base) && !Z_ORDER.has(base)) found.push('z literal')
  if (base === 'transition-all') found.push('transition-all')
  if (THEME_VARIANT.test(token)) found.push('theme variant')
  const colour = COLOUR_UTILITY.exec(base.replace(/^-/, ''))
  if (colour) {
    const value = colour[1]
    if (PALETTE_VALUE.test(value)) found.push('raw colour')
    else if (value.startsWith('[') && (HEX.test(value) || COLOUR_FUNCTION.test(value) || PALETTE_THEME.test(value))) found.push('raw colour')
    const slash = value.lastIndexOf('/')
    if (slash > 0 && !NOT_A_COLOUR.test(value) && !value.slice(0, slash).includes('[')) {
      const step = value.slice(slash + 1)
      if (!step.startsWith('(') && !/\b(?:var|calc)\(/.test(step) && !OPACITY_LADDER.has(step)) found.push('opacity step')
    }
  } else if (base.startsWith('[') && (HEX.test(base) || COLOUR_FUNCTION.test(base))) {
    found.push('raw colour')
  }
  const opacity = /^opacity-(.+)$/.exec(base)
  const computed = (step: string) => step.startsWith('(') || /\b(?:var|calc)\(/.test(step)
  if (opacity && !computed(opacity[1]) && !OPACITY_LADDER.has(opacity[1]) && opacity[1] !== '0' && opacity[1] !== '100') {
    found.push('opacity step')
  }
  return found
}

/** Findings in a string that is not a class list: a colour value or `transition: all`. */
function valueFindings(text: string): string[] {
  const found: string[] = []
  if (WHOLE_COLOUR.test(text) || COLOUR_FUNCTION.test(text)) found.push('raw colour')
  if (/(?:^|[\s;])transition:\s*all\b/.test(text)) found.push('transition-all')
  return found
}

function attribute(element: Node, name: string): Node | undefined {
  for (const attr of (element.attributes as Node[] | undefined) ?? []) {
    if (attr.type === 'JSXAttribute' && ((attr.name as Node)?.value ?? '') === name) return attr
  }
  return undefined
}

function elementName(element: Node): string {
  const name = element.name as Node | undefined
  return name?.type === 'Identifier' ? String(name.value) : ''
}

/** Whether a JSX element is a raw control in the sense of `raw control`. */
function isRawControl(element: Node): boolean {
  const tag = elementName(element)
  if (!RAW_TAGS.has(tag)) return false
  if (tag === 'input') {
    const type = strings(attribute(element, 'type')?.value).join('')
    return !QUIET_INPUTS.has(type)
  }
  if (tag === 'a') return Boolean(attribute(element, 'onClick')) || !attribute(element, 'href')
  return true
}

export function measureSource(path: string, text: string): Record<string, number> {
  const found: Record<string, number> = {}
  const add = (name: string) => { found[name] = (found[name] ?? 0) + 1 }
  const primitive = PRIMITIVES.test(path)
  const round = ROUND_FILES.test(path)
  const module = parseSync(text, { syntax: 'typescript', tsx: path.endsWith('.tsx'), comments: false }) as unknown as Node

  for (const value of strings(module)) {
    const tokens = value.trim().split(/\s+/).filter(Boolean)
    const before = Object.values(found).reduce((a, b) => a + b, 0)
    for (const token of tokens) for (const name of classFindings(token, primitive, round)) add(name)
    if (Object.values(found).reduce((a, b) => a + b, 0) === before) for (const name of valueFindings(value)) add(name)
  }

  walk(module, n => {
    if (n.type === 'KeyValueProperty') {
      const key = n.key as Node | undefined
      const name = String(key?.value ?? '')
      const v = n.value as Node | undefined
      if (name === 'zIndex' && v?.type === 'NumericLiteral' && ![0, 1, -1].includes(Number(v.value))) add('z literal')
      if (name === 'transition' && v?.type === 'StringLiteral' && /^\s*all\b/.test(String(v.value))) add('transition-all')
    }
    if (n.type !== 'JSXOpeningElement') return
    const raw = isRawControl(n)
    if (raw && !primitive) add('raw control')
    const custom = raw || (elementName(n) !== '' && /^[a-z]/.test(elementName(n))
      && Boolean(attribute(n, 'onClick')) && Boolean(attribute(n, 'tabIndex')))
    if (custom && !primitive) {
      const classes = strings(attribute(n, 'className')?.value).join(' ')
      if (!classes.includes('focus-visible:')) add('no focus style')
    }
  }, isImport)
  if (BRAND_FILES.test(path) || TERMINAL_THEMES.test(path) || SYNTAX_THEME.test(path) || APPEARANCE_COLOURS.test(path)) delete found['raw colour']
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

/** The usual ratchet, plus what to use instead for each failing measurement. */
export function run(argv: readonly string[] = process.argv.slice(2)): number {
  const code = main('design', BASELINE, () => measure(), argv)
  if (code === 1 && argv.length === 0) {
    const failing = new Set(compare(load(BASELINE), measure()).regressions.map(line => line.split(': ')[1]?.split(' = ')[0]))
    for (const name of [...failing].sort()) if (HINTS[name]) console.log(`  ${name}: ${HINTS[name]}`)
  }
  return code
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  process.exitCode = run()
}
