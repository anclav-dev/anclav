/* The computer's keys as the browser in the machine takes them (ADR 0009). It
   is Firefox on Linux: ⌘ is held as Ctrl, and the ⌘ shortcuts that Ctrl does
   not make there are sent as the keys that do (⌘← is Home, ⌘[ is Alt+←, ⌘1 is
   Alt+1). Option types the character it makes here, its own key never sent;
   Option+←/→/⌫ move or delete by word. Characters go as themselves (keysyms),
   so the computer's keyboard layout is the one that counts. The window's own
   shortcuts (⌘W, ⌘Q, ⌘H, ⌘M, ⌘`, ⌃⌘F) stay the window's. */

/** A key sent to the machine: an X keysym, pressed or released, with its XKB physical code. */
export type Key = { keysym: number; down: boolean; code?: string }

/** What of a key event counts here. */
export type KeyIn = { key: string; code: string; meta: boolean; alt: boolean; ctrl: boolean; shift: boolean }

import { desktopPlatform } from '~/shared/lib/platform'

export type KeyOut = {
  /** Sent to the machine, in order. */
  keys: Key[]
  /** Left to the window: neither sent nor stopped. */
  pass: boolean
  /** ⌘V: the computer's clipboard goes to the machine before `keys`. */
  paste: boolean
  /** ⌘C or ⌘X: what the machine copies right after may reach the computer. */
  copy: boolean
}

export const XK = {
  BackSpace: 0xff08, Tab: 0xff09, Return: 0xff0d, Escape: 0xff1b, Delete: 0xffff,
  Home: 0xff50, Left: 0xff51, Up: 0xff52, Right: 0xff53, Down: 0xff54,
  PageUp: 0xff55, PageDown: 0xff56, End: 0xff57, Insert: 0xff63,
  ShiftL: 0xffe1, ShiftR: 0xffe2, ControlL: 0xffe3, ControlR: 0xffe4, CapsLock: 0xffe5, AltL: 0xffe9,
} as const

const NAMED: Record<string, number> = {
  Backspace: XK.BackSpace, Tab: XK.Tab, Enter: XK.Return, Escape: XK.Escape, Delete: XK.Delete,
  Home: XK.Home, End: XK.End, PageUp: XK.PageUp, PageDown: XK.PageDown, Insert: XK.Insert,
  ArrowLeft: XK.Left, ArrowUp: XK.Up, ArrowRight: XK.Right, ArrowDown: XK.Down,
  ...Object.fromEntries(Array.from({ length: 12 }, (_, i) => [`F${i + 1}`, 0xffbe + i])),
}

/** The keys a US keyboard prints, by place: ⌘ shortcuts go by the key's place,
 *  whatever the layout prints on it. */
const PLACES: Record<string, string> = {
  Minus: '-', Equal: '=', BracketLeft: '[', BracketRight: ']', Backslash: '\\', Semicolon: ';',
  Quote: "'", Comma: ',', Period: '.', Slash: '/', Backquote: '`', Space: ' ',
}

/** The window's own: ⌘ with these, and ⌃⌘F. */
const WINDOW = new Set(['KeyW', 'KeyQ', 'KeyH', 'KeyM', 'Backquote'])
/** Main-window shell shortcuts that stay with the app when embedded in a pane. */
const EMBEDDED_APP = new Set(['KeyK', 'KeyB', 'Backslash', 'Comma'])

/** The X keysym of a character: Latin-1 as itself, the rest by code point. */
export function keysymOf(char: string): number | null {
  const cp = char.codePointAt(0)
  if (cp === undefined || [...char].length !== 1 || cp < 0x20 || (cp >= 0x7f && cp < 0xa0)) return null
  return cp <= 0xff ? cp : 0x01000000 + cp
}

function placed(code: string): number | null {
  if (/^Key[A-Z]$/.test(code)) return keysymOf(code.slice(3).toLowerCase())
  if (/^Digit[0-9]$/.test(code)) return keysymOf(code.slice(5))
  return PLACES[code] === undefined ? null : keysymOf(PLACES[code])
}

const keyEv = (keysym: number, down: boolean, code?: string): Key =>
  code ? { keysym, down, code } : { keysym, down }
const tap = (keysym: number, code?: string): Key[] => [keyEv(keysym, true, code), keyEv(keysym, false, code)]
/** `keys` with `modifier` let go around them (it is held). */
const releasing = (modifier: number, modCode: string, keys: Key[]): Key[] =>
  [keyEv(modifier, false, modCode), ...keys, keyEv(modifier, true, modCode)]
/** `keys` with `modifier` held around them. */
const holding = (modifier: number, modCode: string, keys: Key[]): Key[] =>
  [keyEv(modifier, true, modCode), ...keys, keyEv(modifier, false, modCode)]

const none = (): KeyOut => ({ keys: [], pass: false, paste: false, copy: false })
const sent = (keys: Key[], more: Partial<KeyOut> = {}): KeyOut => ({ ...none(), keys, ...more })

/** Option+key that moves or deletes by word, as Ctrl+key does there. */
const BY_WORD: Record<string, number> = {
  ArrowLeft: XK.Left, ArrowRight: XK.Right, Backspace: XK.BackSpace, Delete: XK.Delete,
}

export class KeyTranslator {
  /** The keysyms held down for each key pressed here, released with it. */
  private held = new Map<string, number[]>()
  /** ⌘ is down: the machine holds Control for it. */
  private command = false
  private readonly embedded: boolean
  private readonly isLinux: boolean

  constructor(embedded = false, isLinux = desktopPlatform() === 'linux') {
    this.embedded = embedded
    this.isLinux = isLinux
  }

  down(e: KeyIn): KeyOut {
    switch (e.key) {
      case 'Meta': return sent(this.holdCommand())
      case 'Control': return this.press(e.code, e.code === 'ControlRight' ? XK.ControlR : XK.ControlL)
      case 'Shift': return this.press(e.code, e.code === 'ShiftRight' ? XK.ShiftR : XK.ShiftL)
      // Option itself: only what it types.
      case 'Alt': return none()
      // The computer sends its state, not its presses.
      case 'CapsLock': return sent(tap(XK.CapsLock, 'CapsLock'))
      // A character still being composed: the system finishes it.
      case 'Dead': return { ...none(), pass: true }
    }
    if (e.meta) return this.commanded(e)
    if (this.isLinux && e.ctrl && !e.alt) return this.controlledLinux(e)
    if (e.alt && e.code === 'Tab') {
      const shiftHeld = this.held.has('ShiftLeft') || this.held.has('ShiftRight')
      const tab = e.shift && !shiftHeld ? holding(XK.ShiftL, 'ShiftLeft', tap(XK.Tab, 'Tab')) : tap(XK.Tab, 'Tab')
      return sent(holding(XK.AltL, 'AltLeft', tab))
    }
    const byWord = BY_WORD[e.key]
    if (e.alt && byWord !== undefined) return sent(holding(XK.ControlL, 'ControlLeft', tap(byWord, e.code)))
    const keysym = NAMED[e.key] ?? keysymOf(e.key)
    return keysym === null ? none() : this.press(e.code, keysym)
  }

  up(e: KeyIn): KeyOut {
    if (e.key === 'Meta') return sent(this.releaseCommand())
    if (e.key === 'CapsLock') return sent(tap(XK.CapsLock, 'CapsLock'))
    const keys = this.held.get(e.code) ?? []
    this.held.delete(e.code)
    return sent(keys.map(keysym => keyEv(keysym, false, e.code)))
  }

  /** Everything held is let go (the window lost the keys). */
  releaseAll(): Key[] {
    const keys: Key[] = []
    for (const [code, list] of this.held) {
      for (const keysym of list) keys.push(keyEv(keysym, false, code))
    }
    this.held.clear()
    return [...keys, ...this.releaseCommand()]
  }

  /** The keys for Ctrl+V while ⌘/Ctrl may have been let go meanwhile. */
  pasteKeys(): Key[] {
    const v = tap(keysymOf('v') ?? 0, 'KeyV')
    const ctrlDown = this.command || this.held.has('ControlLeft') || this.held.has('ControlRight')
    return ctrlDown ? v : holding(XK.ControlL, 'ControlLeft', v)
  }

  /** Linux Ctrl+<key>: intercepts clipboard sync (Ctrl+C/X/V), preserves embedded
   *  app shell shortcuts, and uses physical `code` so non-Latin layouts work. */
  private controlledLinux(e: KeyIn): KeyOut {
    if (this.embedded && !e.shift && EMBEDDED_APP.has(e.code)) {
      return { ...none(), pass: true }
    }
    if (!e.shift) {
      if (e.code === 'KeyV') return sent([], { paste: true })
      if (e.code === 'KeyC' || e.code === 'KeyX') {
        const ks = placed(e.code) ?? keysymOf(e.key)
        return ks === null ? none() : { ...this.press(e.code, ks), copy: true }
      }
    }
    const keysym = placed(e.code) ?? NAMED[e.key] ?? keysymOf(e.key)
    return keysym === null ? none() : this.press(e.code, keysym)
  }

  private press(code: string, keysym: number): KeyOut {
    this.held.set(code, [...(this.held.get(code) ?? []).filter(k => k !== keysym), keysym])
    return sent([keyEv(keysym, true, code)])
  }

  private holdCommand(): Key[] {
    if (this.command) return []
    this.command = true
    return [keyEv(XK.ControlL, true, 'ControlLeft')]
  }

  private releaseCommand(): Key[] {
    if (!this.command) return []
    this.command = false
    return [keyEv(XK.ControlL, false, 'ControlLeft')]
  }

  /** A key with ⌘ (Control held in the machine). The computer sends no release
   *  for a key pressed with ⌘, so each is a press and a release at once. */
  private commanded(e: KeyIn): KeyOut {
    if (WINDOW.has(e.code) || (e.ctrl && e.code === 'KeyF') || (this.embedded && EMBEDDED_APP.has(e.code))) {
      return { ...none(), pass: true }
    }
    // ⌘ held before the window had the keys: Control goes down now.
    const lead = this.holdCommand()
    const out = this.shortcut(e)
    return out === null ? none() : { ...out, keys: [...lead, ...out.keys] }
  }

  private shortcut(e: KeyIn): KeyOut | null {
    const digit = /^Digit([1-9])$/.exec(e.code)
    if (digit) return sent(releasing(XK.ControlL, 'ControlLeft', holding(XK.AltL, 'AltLeft', tap(keysymOf(digit[1]) ?? 0, e.code))))
    switch (e.code) {
      case 'KeyV': return sent([], { paste: true })
      case 'KeyC': case 'KeyX': return sent(tap(placed(e.code) ?? 0, e.code), { copy: true })
      case 'ArrowLeft': return sent(releasing(XK.ControlL, 'ControlLeft', tap(XK.Home, 'Home')))
      case 'ArrowRight': return sent(releasing(XK.ControlL, 'ControlLeft', tap(XK.End, 'End')))
      case 'ArrowUp': return sent(tap(XK.Home, 'Home'))
      case 'ArrowDown': return sent(tap(XK.End, 'End'))
      case 'Backspace': return sent(releasing(XK.ControlL, 'ControlLeft', [...holding(XK.ShiftL, 'ShiftLeft', tap(XK.Home, 'Home')), ...tap(XK.BackSpace, 'Backspace')]))
      case 'BracketLeft': case 'BracketRight': {
        const back = e.code === 'BracketLeft'
        // ⇧⌘[ and ⇧⌘]: the tab before or after.
        if (e.shift) return sent(releasing(XK.ShiftL, 'ShiftLeft', tap(back ? XK.PageUp : XK.PageDown, back ? 'PageUp' : 'PageDown')))
        return sent(releasing(XK.ControlL, 'ControlLeft', holding(XK.AltL, 'AltLeft', tap(back ? XK.Left : XK.Right, back ? 'ArrowLeft' : 'ArrowRight'))))
      }
    }
    const keysym = placed(e.code) ?? NAMED[e.key] ?? null
    return keysym === null ? null : sent(tap(keysym, e.code))
  }
}

/** Realistic human dwell (ms) between synthetic keydown and keyup on paste shortcuts. */
export const PASTE_DWELL_MS = 35

/** Alt+Tab key sequence for cycling guest browser windows (normal / Private). */
export const SWITCH_WINDOW_KEYS: readonly Key[] = holding(XK.AltL, 'AltLeft', tap(XK.Tab, 'Tab'))

/** Ctrl+V key sequence for pasting clipboard text into the focused guest browser field. */
export const PASTE_KEYS: readonly Key[] = holding(XK.ControlL, 'ControlLeft', tap(keysymOf('v') ?? 0, 'KeyV'))

/** How long after ⌘C or ⌘X the machine's copy is taken, in milliseconds. */
export const COPY_WINDOW_MS = 1000

/** How long after a click/pointer gesture on the page a «Copy» button may write
 *  to the clipboard (covers VNC round-trip + async `navigator.clipboard.writeText`). */
export const CLICK_COPY_WINDOW_MS = 3000

/** Brief settle window after the first non-empty copy within a ⌘C/⌘X gesture so
 *  paired writes (e.g. `execCommand('copy')` + `clipboard.writeText()`) land. */
export const COPY_SETTLE_MS = 150
export const COPY_SUPPRESS_GRACE_MS = 500

/** Whether the machine's copy may reach the computer: only right after the
 *  person asked for it (⌘C, ⌘X, or clicking a page's «Copy» button). */
export class CopyGate {
  private until = -Infinity
  private firstTakenAt: number | null = null
  private settleAfterFirst = true
  private suppressed = false
  private suppressedUntil = -Infinity

  ask(now: number, window = COPY_WINDOW_MS, opts?: { settle?: boolean }) {
    if (this.suppressed || now <= this.suppressedUntil) return
    const nextUntil = now + window
    if (nextUntil > this.until) this.until = nextUntil
    this.firstTakenAt = null
    this.settleAfterFirst = opts?.settle ?? true
  }

  clear() {
    this.until = -Infinity
    this.firstTakenAt = null
  }

  /** Suppresses host clipboard sync while an RFB Vault paste is in flight,
   *  plus a brief grace window after completion so Xvnc's `ServerCutText`
   *  echo never leaks a secret onto the host OS clipboard. */
  suppress(on: boolean, now = performance.now()) {
    this.clear()
    this.suppressed = on
    if (!on) this.suppressedUntil = Math.max(this.suppressedUntil, now + COPY_SUPPRESS_GRACE_MS)
  }

  take(now: number): boolean {
    if (this.suppressed || now <= this.suppressedUntil) {
      this.clear()
      return false
    }
    if (now > this.until) {
      this.clear()
      return false
    }
    if (this.settleAfterFirst && this.firstTakenAt === null) {
      this.firstTakenAt = now
      this.until = Math.min(this.until, now + COPY_SETTLE_MS)
    }
    return true
  }
}
