/* The app's keyboard shortcuts (veil's `lib/keybindings.ts`): what can be
   pressed, what is bound by default and what the person rebound.

   A shortcut is written as in T3: «mod+shift+k», where `mod` is ⌘ on Mac
   and Ctrl elsewhere. Rebindings are remembered in this browser
   (by the core); «Reset» — back to the default. A shortcut works in the
   whole window (`global`) or on a profile's page, for that profile
   (`profile`); a conflict is two actions on the same shortcut: we show it,
   and the first in the list fires. ⌘1…⌘9 (the profiles in the sidebar's
   order), ⌘W (the tab shown in the work area's focused group) and ⌃1…⌃3
   (its groups; Alt elsewhere) are fixed:
   shown, not rebound.

   While the person types (a field, an editable area, the terminal) only the
   moves around the app act (`whileTyping`: the sidebar, Settings, the
   profiles, the right panel, its tools and the work area); what makes or starts something
   in place (a new profile, the machine) leaves the keys to the text. */
import { t } from '~/shared/i18n'

export type KeyScope = 'global' | 'profile'

export type KeyAction = {
  id: string
  label: string
  scope: KeyScope
  /** The default; empty — no shortcut. */
  default: string
  hint?: string
  /** Keys that are not rebound, as shown («mod+1…9»). */
  fixed?: string
  /** It acts while the person types too: it only moves around the app. */
  whileTyping?: boolean
}

export const KEY_ACTIONS: KeyAction[] = [
  { id: 'sidebar.toggle', label: t('Sidebar'), scope: 'global', default: 'mod+b', whileTyping: true },
  { id: 'settings.open', label: t('Settings'), scope: 'global', default: 'mod+,', whileTyping: true },
  { id: 'profile.new', label: t('New profile'), scope: 'global', default: 'mod+n' },
  { id: 'switcher.open', label: t('Go to a profile'), scope: 'global', default: 'mod+k', whileTyping: true },
  { id: 'app.lockAll', label: t('Lock all machines'), scope: 'global', default: '', whileTyping: true },
  { id: 'profile.nth', label: t('Profiles 1–9 in the sidebar'), scope: 'global', default: '', fixed: 'mod+1…9', whileTyping: true },
  { id: 'machine.toggle', label: t('Start or stop the machine'), scope: 'profile', default: 'mod+shift+s' },
  { id: 'panel.toggle', label: t('Tools panel'), scope: 'profile', default: 'mod+alt+b', whileTyping: true },
  { id: 'panel.expand', label: t('Maximize pane'), scope: 'profile', default: 'mod+shift+enter', whileTyping: true },
  { id: 'panes.split', label: t('Split the work area'), scope: 'profile', default: 'mod+\\', whileTyping: true },
  { id: 'terminal.show', label: t('Terminal'), scope: 'profile', default: 'mod+j', whileTyping: true },
  { id: 'terminal.open', label: t('New terminal tab'), scope: 'profile', default: 'mod+t', whileTyping: true },
  { id: 'files.show', label: t('Files'), scope: 'profile', default: 'mod+shift+f', whileTyping: true },
  { id: 'browser.show', label: t('Browser'), scope: 'profile', default: 'mod+shift+b', whileTyping: true },
  { id: 'pane.close', label: t('Close the tab'), scope: 'global', default: '', fixed: 'mod+w', whileTyping: true },
  // VS Code's ⌘1…⌘3; here ⌘1…⌘9 are the profiles', so ⌃ on Mac (Alt elsewhere).
  { id: 'group.nth', label: t('Groups 1–3 of the work area'), scope: 'profile', default: '', fixed: isMacPlatform() ? 'ctrl+1…3' : 'alt+1…3', whileTyping: true },
]

export const SCOPE_LABEL: Record<KeyScope, string> = {
  global: t('the whole app'),
  profile: t('a profile\'s page'),
}

/** ⌘1…⌘9 (Ctrl elsewhere) with nothing else held: the profile's place in the
 *  sidebar, from 1; `null` for any other press. It acts while typing too. */
export function profileNumberOf(e: KeyEventLike, isMac = true): number | null {
  const mod = isMac ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey
  if (!mod || e.altKey || e.shiftKey) return null
  const n = Number(keyOf(e))
  return Number.isInteger(n) && n >= 1 && n <= 9 ? n : null
}

/** ⌃1…⌃3 on Mac (Alt+1…3 elsewhere) with nothing else held: a group of the
 *  work area, from 1; `null` for any other press. */
export function groupNumberOf(e: KeyEventLike, isMac = true): number | null {
  const held = isMac ? e.ctrlKey && !e.metaKey && !e.altKey : e.altKey && !e.ctrlKey && !e.metaKey
  if (!held || e.shiftKey) return null
  const n = Number(keyOf(e))
  return Number.isInteger(n) && n >= 1 && n <= 3 ? n : null
}

/** ⌘W (Ctrl+W elsewhere) with nothing else held: closes the focused pane. */
export function isCloseKey(e: KeyEventLike, isMac = true): boolean {
  const mod = isMac ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey
  return mod && !e.altKey && !e.shiftKey && keyOf(e) === 'w'
}

/** A signal within the tab: rebindings changed. */
export const KEYBINDINGS_EVENT = 'anclav:keybindings'

export type Overrides = Record<string, string>

const MODIFIERS = ['mod', 'ctrl', 'alt', 'shift', 'meta'] as const
type Modifier = (typeof MODIFIERS)[number]

export type Shortcut = { key: string; mod: boolean; ctrl: boolean; alt: boolean; shift: boolean; meta: boolean }

/** «mod+shift+k» → parts; something unclear — `null`. */
export function parseShortcut(value: string): Shortcut | null {
  const raw = String(value || '').trim().toLowerCase()
  if (!raw) return null
  // «mod++» — plus as a key: the last «+» after the modifiers.
  const parts = raw.endsWith('++') ? [...raw.slice(0, -2).split('+'), '+'] : raw.split('+')
  const key = parts.pop() || ''
  if (!key) return null
  const out: Shortcut = { key, mod: false, ctrl: false, alt: false, shift: false, meta: false }
  for (const part of parts) {
    if (!(MODIFIERS as readonly string[]).includes(part)) return null
    out[part as Modifier] = true
  }
  return out
}

/** Parts → «mod+shift+k» (the modifier order is fixed). */
export function formatShortcut(s: Shortcut): string {
  return [...MODIFIERS.filter(m => s[m]), s.key].join('+')
}

/** How to name the key on screen: ⌘⇧K on Mac, Ctrl+Shift+K elsewhere. */
export function shortcutLabel(value: string, isMac = true): string {
  const parts = shortcutParts(value, isMac)
  return isMac ? parts.join('') : parts.join('+')
}

/** The keys of a shortcut one by one, for key caps: [⇧, ⌘, K] on Mac,
 *  [Ctrl, Shift, K] elsewhere. Unreadable — none. */
export function shortcutParts(value: string, isMac = true): string[] {
  const s = parseShortcut(value)
  if (!s) return []
  const names: Record<string, string> = {
    enter: 'Enter', escape: 'Esc', arrowup: '↑', arrowdown: '↓',
    arrowleft: '←', arrowright: '→', backspace: isMac ? '⌫' : 'Backspace', space: 'Space',
    tab: 'Tab', ',': ',', '.': '.',
  }
  const key = names[s.key] ?? (s.key.length === 1 ? s.key.toUpperCase() : s.key[0].toUpperCase() + s.key.slice(1))
  const mods = isMac
    ? [s.ctrl && '⌃', s.alt && '⌥', s.shift && '⇧', (s.mod || s.meta) && '⌘']
    : [(s.mod || s.ctrl) && 'Ctrl', s.alt && 'Alt', s.shift && 'Shift', s.meta && 'Win']
  return [...(mods.filter(Boolean) as string[]), key]
}

type KeyEventLike = {
  key: string; code?: string; metaKey: boolean; ctrlKey: boolean; altKey: boolean; shiftKey: boolean
  /** Where the press goes: text being typed keeps most shortcuts out. */
  target?: EventTarget | null
}

/** The pressed key without the layout: on a non-Latin layout «k» is another letter,
 *  and with Alt on Mac the letter changes («˚»). We take the physical key
 *  (`code`). */
function keyOf(e: KeyEventLike): string {
  const code = e.code || ''
  if (/^Key[A-Z]$/.test(code)) return code.slice(3).toLowerCase()
  if (/^Digit\d$/.test(code)) return code.slice(5)
  const byCode: Record<string, string> = {
    Comma: ',', Period: '.', Slash: '/', Semicolon: ';', Quote: "'", BracketLeft: '[',
    BracketRight: ']', Minus: '-', Equal: '=', Backquote: '`', Backslash: '\\',
  }
  if (byCode[code]) return byCode[code]
  const key = e.key.toLowerCase()
  return key === ' ' ? 'space' : key === 'esc' ? 'escape' : key
}

/** A press → a shortcut (for recording in the editor). A single
 *  modifier is not a shortcut: `null`. */
export function shortcutOfEvent(e: KeyEventLike, isMac = true): string | null {
  const key = keyOf(e)
  if (['meta', 'control', 'alt', 'shift', 'os', 'capslock'].includes(key)) return null
  const s: Shortcut = {
    key, mod: isMac ? e.metaKey : e.ctrlKey, ctrl: isMac ? e.ctrlKey : false,
    alt: e.altKey, shift: e.shiftKey, meta: isMac ? false : e.metaKey,
  }
  return formatShortcut(s)
}

/** Whether a press matches a shortcut. */
export function matchesShortcut(e: KeyEventLike, value: string, isMac = true): boolean {
  if (!value) return false
  const want = parseShortcut(value)
  const got = shortcutOfEvent(e, isMac)
  return Boolean(want && got && formatShortcut(want) === got)
}

/** Effective shortcuts: defaults, with the person's rebindings on top.
 *  An empty string in a rebinding means «no shortcut». */
export function resolveBindings(overrides: Overrides = {}): Record<string, string> {
  const out: Record<string, string> = {}
  for (const action of KEY_ACTIONS) {
    const own = overrides[action.id]
    const value = own === undefined ? action.default : own
    out[action.id] = value && parseShortcut(value) ? formatShortcut(parseShortcut(value)!) : ''
  }
  return out
}

/** Whether two actions can hear the same press: one of the whole app hears it
 *  on every page, a profile's page's ones there only. */
function overlap(a: KeyAction, b: KeyAction): boolean {
  return a.scope === b.scope || a.scope === 'global' || b.scope === 'global'
}

/** Conflicts: action → other actions that hear its shortcut too. A rebinding
 *  never makes one (`rebind` swaps); one is left only from older settings. */
export function conflicts(bindings: Record<string, string>): Record<string, string[]> {
  const out: Record<string, string[]> = {}
  for (const a of KEY_ACTIONS) {
    const mine = bindings[a.id]
    if (!mine) continue
    const others = KEY_ACTIONS.filter(b => b.id !== a.id && bindings[b.id] === mine && overlap(a, b))
    if (others.length) out[a.id] = others.map(o => o.id)
  }
  return out
}

/** What giving `id` the shortcut `value` does: `refused` — keys that are not
 *  rebound have it (⌘1…9); otherwise the new overrides, and the actions that
 *  had `value` and now have `id`'s old shortcut (none when it had none). */
export type Rebinding =
  | { refused: true; by: string }
  | { refused: false; overrides: Overrides; swapped: string[] }

export function rebind(overrides: Overrides, id: string, value: string): Rebinding {
  const action = KEY_ACTIONS.find(a => a.id === id)
  const fixed = action && KEY_ACTIONS.find(b => b.fixed && overlap(action, b) && fixedHas(b.fixed, value))
  if (fixed) return { refused: true, by: fixed.id }
  const bindings = resolveBindings(overrides)
  const old = bindings[id] ?? ''
  let next = withBinding(overrides, id, value)
  const swapped = action
    ? KEY_ACTIONS.filter(b => b.id !== id && !b.fixed && bindings[b.id] === value && overlap(action, b)).map(b => b.id)
    : []
  for (const other of swapped) next = withBinding(next, other, old)
  return { refused: false, overrides: next, swapped }
}

/** Whether fixed keys («mod+w», or a range «mod+1…9») hold `value`. */
function fixedHas(fixed: string, value: string): boolean {
  const [first, last] = fixed.split('…')
  const s = parseShortcut(value)
  const from = parseShortcut(first)
  if (!s || !from) return false
  if (!last) return formatShortcut(s) === formatShortcut(from)
  return formatShortcut({ ...s, key: from.key }) === formatShortcut(from) && s.key >= from.key && s.key <= last
}

/** A shortcut that macOS or the app window itself may not hand to the
 *  app: ⌘Q, ⌘W, ⌘H, ⌘M, ⌘Tab. It can be recorded, but we warn. (veil also
 *  warned on ⌘T and ⌘N, which its window menu took; ours has no such items.) */
export function reservedBySystem(value: string): boolean {
  const s = parseShortcut(value)
  if (!s || !(s.mod || s.meta)) return false
  return !s.shift && !s.alt && ['q', 'w', 'tab', 'h', 'm'].includes(s.key)
}

/** Shortcuts the operating system or the app window keeps for itself:
 *  the page never gets the press (quit, close, hide, copy, paste, reload…).
 *  Returns what the system does with it; empty — free. Values are written
 *  as stored (`mod` — ⌘ on Mac, Ctrl elsewhere). */
export function systemShortcut(value: string, isMac = true): string {
  const s = parseShortcut(value)
  if (!s) return ''
  const v = formatShortcut(s)
  const common: Record<string, string> = {
    'mod+q': t('quits the app'), 'mod+w': t('closes the window'),
    'mod+c': t('copies'), 'mod+v': t('pastes'), 'mod+x': t('cuts'), 'mod+a': t('selects all'),
    'mod+z': t('undoes'), 'mod+shift+z': t('redoes'),
    'mod+r': t('reloads the window'), 'mod+shift+r': t('reloads the window'),
    'mod+tab': t('switches apps'), 'mod+space': t('opens the system search or switches the keyboard layout'),
  }
  const mac: Record<string, string> = {
    'mod+h': t('hides the app'), 'mod+alt+h': t('hides the other apps'), 'mod+m': t('minimises the window'),
    'mod+`': t('switches the app\'s windows'), 'mod+ctrl+f': t('turns full screen on and off'),
    'mod+ctrl+q': t('locks the screen'), 'mod+shift+3': t('takes a screenshot'),
    'mod+shift+4': t('takes a screenshot'), 'mod+shift+5': t('takes a screenshot'),
    'ctrl+space': t('switches the keyboard layout'), 'mod+alt+escape': t('opens «Force Quit»'),
  }
  const other: Record<string, string> = {
    'mod+y': t('redoes'), 'alt+f4': t('closes the window'), 'alt+tab': t('switches apps'),
    'alt+space': t('opens the window menu'), 'mod+alt+delete': t('opens the system menu'),
  }
  const reason = common[v] ?? (isMac ? mac[v] : other[v])
  if (reason) return reason
  // The Windows / Super key belongs to the system outside a Mac.
  if (!isMac && s.meta) return t('uses the system key, which belongs to the system')
  return ''
}

export function readOverrides(raw: string | null | undefined): Overrides {
  try {
    const data = raw ? JSON.parse(raw) as unknown : {}
    if (!data || typeof data !== 'object' || Array.isArray(data)) return {}
    const known = new Set(KEY_ACTIONS.map(a => a.id))
    return Object.fromEntries(Object.entries(data as Record<string, unknown>)
      .filter(([k, v]) => known.has(k) && typeof v === 'string')) as Overrides
  } catch {
    // A corrupted record — as with no rebindings: defaults.
    return {}
  }
}

/** Change one binding; it matches the default — the record is removed. */
export function withBinding(overrides: Overrides, id: string, value: string | null): Overrides {
  const next = { ...overrides }
  const action = KEY_ACTIONS.find(a => a.id === id)
  if (!action || value === null || value === action.default) delete next[id]
  else next[id] = value
  return next
}

/** Which action of the general scope is waiting for this press (the
 *  first in the list). */
export function globalActionFor(e: KeyEventLike, bindings: Record<string, string>, isMac = true): string {
  return actionFor(e, bindings, 'global', isMac)
}

/** The action of `scope` a press is the shortcut of; empty — none, or one that
 *  does not act while the person types and they do. */
export function actionFor(e: KeyEventLike, bindings: Record<string, string>, scope: KeyScope, isMac = true): string {
  const typing = isTyping(e.target)
  for (const a of KEY_ACTIONS) {
    if (a.scope === scope && !a.fixed && matchesShortcut(e, bindings[a.id], isMac)) {
      return typing && !a.whileTyping ? '' : a.id
    }
  }
  return ''
}

/** Whether a key press goes into text the person types (a field, an editable
 *  area, the terminal's input): the page's shortcuts that act on something
 *  leave it alone. */
export function isTyping(target: EventTarget | null | undefined): boolean {
  if (!target || !(target instanceof HTMLElement)) return false
  if (target.isContentEditable || target.tagName === 'TEXTAREA') return true
  if (!(target instanceof HTMLInputElement)) return false
  return !['button', 'checkbox', 'radio', 'range', 'color', 'file', 'submit', 'reset'].includes(target.type)
}

export function isMacPlatform(): boolean {
  try {
    return /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent || '')
  } catch {
    // Outside a browser (tests) — as on Mac.
    return true
  }
}
