/* One terminal's screen: xterm with the settings applied (and applied again
   when they change), drawn by WebGL, and its quirks in a web view handled at
   their root:
   - WebGL draws the cells on the grid xterm measures (box-drawing characters
     by xterm itself), where WebKit's DOM text drifted off it and left gaps
     between lines; a lost GL context falls back to the DOM renderer. Only a
     screen on the page holds a GL context: WebKit caps them (the oldest is
     taken away past the cap, maybe the one in view) and each keeps GPU
     memory, so a screen taken out lets its context go and gets a new one
     when it is put back;
   - the wheel over the terminal scrolls the terminal only: at the end of its
     scrollback xterm lets the event go on, and the page around it scrolled;
   - the screen lives in a box the page moves between hosts (another pane,
     another window): xterm pauses drawing while the box is away, so a box put
     back is fitted and fully redrawn at once, not when it happens to notice;
   - characters are as wide as the machine's programs count them (Unicode 11:
     an emoji takes two cells), or the line being edited drifts off the cursor;
   - ⌘ keys act as in the usual terminal apps (`commandKey`).
   The connection to the shell is the caller's. */
import { FitAddon } from '@xterm/addon-fit'
import { Unicode11Addon } from '@xterm/addon-unicode11'
import { WebLinksAddon } from '@xterm/addon-web-links'
import { WebglAddon } from '@xterm/addon-webgl'
import { Terminal } from '@xterm/xterm'
import '@xterm/xterm/css/xterm.css'

import type { TerminalSettings } from '~/shared/api'
import { APPEARANCE_EVENT, APPEARANCE_KEY } from '~/shared/appearance'
import { t } from '~/shared/i18n'
import { isMacPlatform } from '~/shared/lib/keybindings'
import { clipboard } from '~/shared/ui/context-menu'

import { commandKey, createPasteGuard, runCommandKey } from './keys'
import { onTerminalSettings, terminalSettings, xtermOptions } from './settings'

export type TerminalView = {
  term: Terminal
  /** The screen's wrapper, moved between hosts. */
  box: HTMLDivElement
  /** Puts the screen into `host`, fitted and drawn. */
  mount(host: HTMLElement): void
  /** Takes the screen out of the page; it keeps its content. */
  unmount(): void
  /** Fits the screen to its host; nothing while the host has no size. */
  fit(): void
  /** Settles once the screen was first fitted in the page: its real columns
   *  (a new shell's greeting is laid out for them). */
  sized: Promise<void>
  dispose(): void
}

/** How much drawn output is told at once. Below the core's resume mark
 *  (`RESUME` in apps/desktop/src/terminal_screen.rs). */
const DRAWN_STEP = 64 * 1024

/** A shell's output onto a screen: `write` takes it as the core sends it
 *  (raw bytes), and once drawn it is told to `tellTo`'s receiver in steps, so
 *  the core reads the shell only as fast as the screen draws it. What is drawn
 *  before there is a receiver is told to the first one. */
export function shellOutput(term: Terminal) {
  let drawn = 0
  let to: ((bytes: number) => void) | null = null
  const tell = (least: number) => {
    if (!to || drawn < least || drawn === 0) return
    to(drawn)
    drawn = 0
  }
  return {
    write(bytes: Uint8Array) {
      term.write(bytes, () => {
        drawn += bytes.length
        tell(DRAWN_STEP)
      })
    },
    tellTo(next: (bytes: number) => void) {
      to = next
      tell(0)
    },
  }
}

/** Whether this page can draw with WebGL 2 at all: asked once, on a canvas of
 *  its own whose context is let go at once (WebKit caps live contexts). */
let webgl2: boolean | null = null
function canDrawWebgl(): boolean {
  if (webgl2 === null) {
    try {
      const gl = document.createElement('canvas').getContext('webgl2')
      webgl2 = gl !== null
      gl?.getExtension('WEBGL_lose_context')?.loseContext()
    } catch {
      webgl2 = false
    }
  }
  return webgl2
}

/** The WebGL addon, or none where WebGL 2 cannot be had: an addon that fails
 *  as it loads leaves xterm a renderer hook that throws on the next change of
 *  colours, so it is never made there. */
function webglAddon(): WebglAddon | null {
  return canDrawWebgl() ? new WebglAddon() : null
}

/** Draws the screen with WebGL; with none, or once its context is lost, xterm's
 *  DOM renderer stays (`lost` is told). The addon drawing, if any. */
export function drawWithWebgl(term: Terminal, make: () => WebglAddon | null = webglAddon, lost = () => {}): WebglAddon | null {
  let gl: WebglAddon | null = null
  try {
    gl = make()
    if (!gl) return null
    const active = gl
    active.onContextLoss(() => {
      active.dispose()
      lost()
    })
    term.loadAddon(active)
    return active
  } catch {
    // No WebGL here: dispose any listeners the addon attached before failing.
    try { gl?.dispose() } catch { /* half-initialized addon */ }
    return null
  }
}

/** A screen's WebGL renderer while it is on the page: `show` draws with one
 *  (once), `hide` lets it go. */
export function webglWhileShown(term: Terminal, make?: () => WebglAddon | null) {
  let gl: WebglAddon | null = null
  return {
    show() {
      if (!gl) gl = drawWithWebgl(term, make, () => { gl = null })
    },
    hide() {
      const was = gl
      gl = null
      try { was?.dispose() } catch { /* the terminal was taken apart */ }
    },
  }
}

/** The dim line a terminal shows when its shell ends. */
export function endedLine(code: number | null): string {
  const tail = code === null ? '' : t(', code {code}', { code })
  return `\r\n\u001b[2m[${t('ssh ended{code}', { code: tail })}]\u001b[0m\r\n`
}

export function createView({ onData, onResize, onLink, onBell }: {
  onData: (data: string) => void
  onResize: (cols: number, rows: number) => void
  onLink: (uri: string) => void
  onBell: () => void
}): TerminalView {
  const box = document.createElement('div')
  box.className = 'h-full w-full'
  const term = new Terminal({
    ...xtermOptions(terminalSettings()),
    // Links (written out, or marked by the program) open in the profile's
    // browser, never on the computer (ADR 0010).
    linkHandler: { activate: (_e, uri) => onLink(uri), allowNonHttpProtocols: false },
    // `term.unicode` (character widths) is a proposed API in xterm 5.
    allowProposedApi: true,
  })
  const fit = new FitAddon()
  term.loadAddon(fit)
  term.loadAddon(new Unicode11Addon())
  term.unicode.activeVersion = '11'
  let disposed = false
  const pasteGuard = createPasteGuard()
  const onPaste = (e: ClipboardEvent) => {
    if (!pasteGuard.consumeNativePaste()) return
    e.preventDefault()
    e.stopImmediatePropagation()
  }
  if (isMacPlatform()) {
    // Capture phase suppresses any native `paste` dispatched by the macOS Edit
    // menu right after a handled `⌘V` keydown so `term.paste()` runs once.
    box.addEventListener('paste', onPaste, true)
    term.attachCustomKeyEventHandler(e => {
      const act = commandKey(e)
      if (!act) return true
      // Every phase of the press is ours; it acts once, as it goes down.
      e.preventDefault()
      if (e.type === 'keydown') {
        if (act === 'paste') pasteGuard.arm()
        runCommandKey(term, act, clipboard, () => disposed)
      }
      return false
    })
  }
  term.loadAddon(new WebLinksAddon((_e, uri) => onLink(uri)))
  term.onData(onData)
  term.onResize(({ cols, rows }) => onResize(cols, rows))
  term.onBell(onBell)

  // The wheel over the terminal is the terminal's: xterm scrolls its buffer
  // (or sends arrows to a full-screen program) and the page never moves.
  box.addEventListener('wheel', e => e.preventDefault(), { passive: false })
  // Copy on select: on the release that ends a selection (a gesture, so the
  // clipboard takes it).
  box.addEventListener('mouseup', () => {
    if (terminalSettings().copyOnSelect && term.hasSelection()) void clipboard.write(term.getSelection())
  })

  const fitNow = () => {
    if (!box.isConnected) return
    try { fit.fit() } catch { /* no size yet */ }
  }
  const applySettings = (next: TerminalSettings) => {
    term.options = xtermOptions(next)
    fitNow()
  }
  const stopSettings = onTerminalSettings(applySettings)
  const onAppearance = () => applySettings(terminalSettings())
  const onStorage = (e: StorageEvent) => {
    if (e.key === APPEARANCE_KEY || e.key === null) onAppearance()
  }
  window.addEventListener(APPEARANCE_EVENT, onAppearance)
  window.addEventListener('storage', onStorage)

  let opened = false
  const webgl = webglWhileShown(term)
  let markSized = () => {}
  const sized = new Promise<void>(resolve => { markSized = resolve })

  return {
    term,
    box,
    mount(host) {
      if (box.parentElement !== host) host.appendChild(box)
      if (!opened) {
        // On the page first: xterm measures letters from the live page.
        term.open(box)
        opened = true
        // The first real size: once the letters are measured and the page is laid out.
        void (document.fonts?.ready ?? Promise.resolve()).then(() => window.requestAnimationFrame(() => {
          fitNow()
          markSized()
        }))
      }
      webgl.show()
      fitNow()
      term.refresh(0, term.rows - 1)
    },
    unmount() {
      webgl.hide()
      box.remove()
    },
    fit: fitNow,
    sized,
    dispose() {
      disposed = true
      box.removeEventListener('paste', onPaste, true)
      stopSettings()
      window.removeEventListener(APPEARANCE_EVENT, onAppearance)
      window.removeEventListener('storage', onStorage)
      try { term.dispose() } catch { /* already taken apart */ }
      box.remove()
    },
  }
}
