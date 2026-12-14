/* The terminal's settings as every terminal in this window uses them: read
   from the core once, then kept current by its `terminal-settings` event, so a
   change in Settings reaches each open terminal at once. What they mean to
   xterm is `xtermOptions`. Loads no xterm. */
import type { ITerminalOptions } from '@xterm/xterm'

import { api, type TerminalSettings } from '~/shared/api'

import { themeColours, xtermTheme } from './themes'

/** The core's defaults, until its own are read. */
export const DEFAULT_TERMINAL_SETTINGS: TerminalSettings = {
  fontFamily: null, fontSize: 12, lineHeight: 120, letterSpacing: 0, fontWeight: 400, boldWeight: 700,
  cursorStyle: 'block', cursorBlink: true, theme: 'anclav', scrollback: 5000, copyOnSelect: false,
  optionAsMeta: false, rightClick: 'menu', bell: 'none', confirmClose: true, openIn: 'page', greeting: true,
}

let current = DEFAULT_TERMINAL_SETTINGS
let loading: Promise<TerminalSettings> | null = null
const listeners = new Set<(s: TerminalSettings) => void>()

function take(next: TerminalSettings) {
  current = next
  for (const fn of listeners) fn(next)
}

/** The settings, read from the core the first time. */
export function loadTerminalSettings(): Promise<TerminalSettings> {
  loading ??= (() => {
    api.onTerminalSettings(take)
    return api.terminalSettings().then(s => { take(s); return s }, () => current)
  })()
  return loading
}

export function terminalSettings(): TerminalSettings {
  return current
}

export function onTerminalSettings(listener: (s: TerminalSettings) => void): () => void {
  listeners.add(listener)
  return () => { listeners.delete(listener) }
}

/** The app's own monospace stack (`--font-mono`). */
export function appMono(): string {
  try {
    return getComputedStyle(document.documentElement).getPropertyValue('--font-mono').trim() || 'ui-monospace, monospace'
  } catch {
    return 'ui-monospace, monospace'
  }
}

/** The settings as xterm's options. An installed font is asked for by name,
 *  the app's stack behind it. */
export function xtermOptions(s: TerminalSettings, mono = appMono()): ITerminalOptions {
  return {
    fontFamily: s.fontFamily ? `"${s.fontFamily.replaceAll('"', '')}", ${mono}` : mono,
    fontSize: s.fontSize,
    lineHeight: s.lineHeight / 100,
    letterSpacing: s.letterSpacing,
    fontWeight: s.fontWeight as ITerminalOptions['fontWeight'],
    fontWeightBold: s.boldWeight as ITerminalOptions['fontWeightBold'],
    cursorStyle: s.cursorStyle,
    cursorInactiveStyle: 'outline',
    cursorBlink: s.cursorBlink,
    scrollback: s.scrollback,
    macOptionIsMeta: s.optionAsMeta,
    // ⌥-click selects text even in a program that takes the mouse (vim, tmux).
    macOptionClickForcesSelection: true,
    // A right click never selects a word by itself: the menu acts on what the
    // person selected.
    rightClickSelectsWord: false,
    theme: xtermTheme(themeColours(s.theme)),
  }
}
