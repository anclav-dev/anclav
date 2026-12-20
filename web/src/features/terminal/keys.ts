/* The terminal's own keys, beside the ones xterm turns into bytes. Loads no
   xterm. */
import { isMacPlatform } from '~/shared/lib/keybindings'

export type TerminalCommandAction = { send: string } | 'clear' | 'copy' | 'paste'

export type TerminalCommandTarget = {
  clear(): void
  hasSelection(): boolean
  getSelection(): string
  paste(data: string): void
  input(data: string, wasUserInput?: boolean): void
}

export type TerminalClipboard = {
  read(): Promise<string | null>
  write(text: string): Promise<void>
}

/** Terminal keyboard shortcuts: on macOS (as in iTerm2), ⌘← and ⌘→ go to the
 *  line's start and end, ⌘⌫ deletes to its start (the keys readline knows for
 *  them), ⌘K clears the screen and scrollback, and ⌘C / ⌘V copy and paste; on
 *  Linux/non-Mac, Ctrl+Shift+C / Ctrl+Shift+V copy and paste (leaving bare
 *  Ctrl+C / Ctrl+V to the shell and Ctrl+Shift+W to tab close). Matched by
 *  physical key (`e.code`) so they work on non-Latin keyboard layouts too. */
export function commandKey(
  e: Pick<KeyboardEvent, 'key' | 'code' | 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey'>,
  isMac = isMacPlatform(),
): TerminalCommandAction | null {
  if (!isMac) {
    if (!e.ctrlKey || !e.shiftKey || e.metaKey || e.altKey) return null
    if (e.code === 'KeyC' || (!e.code && e.key.toLowerCase() === 'c')) return 'copy'
    if (e.code === 'KeyV' || (!e.code && e.key.toLowerCase() === 'v')) return 'paste'
    return null
  }
  if (!e.metaKey || e.ctrlKey || e.altKey || e.shiftKey) return null
  if (e.key === 'ArrowLeft' || e.code === 'ArrowLeft') return { send: '\u0001' }
  if (e.key === 'ArrowRight' || e.code === 'ArrowRight') return { send: '\u0005' }
  if (e.key === 'Backspace' || e.code === 'Backspace') return { send: '\u0015' }
  // The physical key (`e.code`), whatever letter the active layout produces.
  if (e.code === 'KeyK' || (!e.code && e.key.toLowerCase() === 'k')) return 'clear'
  if (e.code === 'KeyC' || (!e.code && e.key.toLowerCase() === 'c')) return 'copy'
  if (e.code === 'KeyV' || (!e.code && e.key.toLowerCase() === 'v')) return 'paste'
  return null
}

const NATIVE_PASTE_SUPPRESS_MS = 150

/** One-shot guard that suppresses a native `paste` event fired immediately
 *  after a handled `⌘V` keydown (e.g. macOS WKWebView Edit menu), preventing
 *  double-paste while leaving Edit-menu and right-click pastes untouched. */
export function createPasteGuard(now: () => number = () => Date.now()) {
  let suppressUntil = 0
  return {
    arm() {
      suppressUntil = now() + NATIVE_PASTE_SUPPRESS_MS
    },
    consumeNativePaste(): boolean {
      if (suppressUntil === 0) return false
      const active = now() <= suppressUntil
      suppressUntil = 0
      return active
    },
  }
}

/** Runs a terminal shortcut on `keydown`. */
export function runCommandKey(
  term: TerminalCommandTarget,
  act: TerminalCommandAction,
  io: TerminalClipboard,
  isDisposed: () => boolean = () => false,
): void {
  if (act === 'clear') {
    term.clear()
  } else if (act === 'copy') {
    if (term.hasSelection()) void io.write(term.getSelection()).catch(() => {})
  } else if (act === 'paste') {
    void io.read().then(text => { if (!isDisposed() && text) term.paste(text) }).catch(() => {})
  } else {
    term.input(act.send, true)
  }
}
