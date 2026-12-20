/* Regressions for:
   1. Closing a detached Terminal 1 tab ends the live PTY via
      `api.terminalWindowClose(id, true)` even when `session.handle` is null.
   2. `createView` attaches keyboard copy/paste shortcuts and the native paste
      guard on Linux (non-Mac) as well as macOS. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import './dom.ts'
import { bringBack, closeTerminal, reopen, showInWindow, terminalFor, watchShells } from '../src/features/terminal/sessions.ts'
import { createView } from '../src/features/terminal/view.ts'
import { api, type TerminalHandle, type TerminalSettings } from '../src/shared/api.ts'

const orig = {
  openTerminal: api.openTerminal,
  terminalSettings: api.terminalSettings,
  terminalGreeting: api.terminalGreeting,
  terminalWindowShow: api.terminalWindowShow,
  terminalWindowClose: api.terminalWindowClose,
  getProfile: api.getProfile,
  onTerminalMoved: api.onTerminalMoved,
  onTerminalEnded: api.onTerminalEnded,
  clipboardText: api.clipboardText,
  clipboardWrite: api.clipboardWrite,
}

const baseSettings: TerminalSettings = {
  fontFamily: null,
  fontSize: 13,
  lineHeight: 120,
  letterSpacing: 0,
  fontWeight: 400,
  boldWeight: 700,
  cursorStyle: 'block',
  cursorBlink: false,
  theme: 'anclav',
  scrollback: 1000,
  copyOnSelect: false,
  optionAsMeta: false,
  rightClick: 'menu',
  bell: 'none',
  confirmClose: false,
  openIn: 'window',
  greeting: false,
}

const tick = () => new Promise(r => setTimeout(r, 20))

function makeHandle(onClose: () => void): TerminalHandle {
  return {
    write: async () => {},
    drawn: async () => {},
    resize: async () => {},
    close: async () => { onClose() },
  }
}

afterEach(() => {
  Object.assign(api, orig)
  closeTerminal('detached-win', 1)
  closeTerminal('moved-away', 1)
  closeTerminal('popped-out', 1)
  closeTerminal('inline-term', 1)
})

describe('detached Terminal 1 close terminates the live PTY', () => {
  it('calls terminalWindowClose(id, true) when openIn is window and handle is null', async () => {
    const closeCalls: Array<{ id: string; end: boolean | undefined }> = []
    let shown = 0
    api.terminalSettings = async () => baseSettings
    api.terminalGreeting = async () => {}
    api.getProfile = async () => { throw new Error('skip greeting facts') }
    api.terminalWindowShow = async () => { shown += 1 }
    api.terminalWindowClose = async (id, end) => { closeCalls.push({ id, end }) }

    const s = await terminalFor('detached-win', 1)
    await tick()
    assert.equal(s.state, 'away')
    assert.equal(s.handle, null)
    assert.equal(shown, 1)

    closeTerminal('detached-win', 1)
    await tick()
    assert.deepEqual(closeCalls, [{ id: 'detached-win', end: true }])
  })

  it('calls terminalWindowClose(id, true) for an away session created by onTerminalMoved with null handle', async () => {
    const closeCalls: Array<{ id: string; end: boolean | undefined }> = []
    let moved: ((change: { id: string; away: boolean }) => void) | null = null
    api.onTerminalMoved = listener => { moved = listener; return () => {} }
    api.onTerminalEnded = () => () => {}
    api.terminalWindowClose = async (id, end) => { closeCalls.push({ id, end }) }

    watchShells()
    assert.ok(moved, 'watchShells registers onTerminalMoved')
    moved!({ id: 'moved-away', away: true })

    closeTerminal('moved-away', 1)
    await tick()
    assert.deepEqual(closeCalls, [{ id: 'moved-away', end: true }])
  })

  it('calls handle.close() and terminalWindowClose(id, true) when closing a popped-out Terminal 1', async () => {
    const closeCalls: Array<{ id: string; end: boolean | undefined }> = []
    let handleClosed = 0
    api.terminalGreeting = async () => {}
    api.getProfile = async () => { throw new Error('skip greeting facts') }
    api.terminalWindowShow = async () => {}
    api.terminalWindowClose = async (id, end) => { closeCalls.push({ id, end }) }
    api.openTerminal = async () => ({
      handle: makeHandle(() => { handleClosed += 1 }),
      away: false,
    })

    const host = document.createElement('div')
    document.body.appendChild(host)
    try {
      reopen('popped-out', 1)
      const s = await terminalFor('popped-out', 1)
      s.view?.mount(host)
      while (s.state !== 'live') await tick()

      showInWindow('popped-out')
      while (s.state !== 'away') await tick()

      closeTerminal('popped-out', 1)
      await tick()
      assert.equal(handleClosed, 1)
      assert.deepEqual(closeCalls, [{ id: 'popped-out', end: true }])
    } finally {
      host.remove()
    }
  })

  it('keeps bringBack non-destructive and skips terminalWindowClose for inline terminals', async () => {
    const closeCalls: Array<{ id: string; end: boolean | undefined }> = []
    let handleClosed = 0
    api.terminalGreeting = async () => {}
    api.getProfile = async () => { throw new Error('skip greeting facts') }
    api.terminalWindowClose = async (id, end) => { closeCalls.push({ id, end }) }
    api.openTerminal = async () => ({
      handle: makeHandle(() => { handleClosed += 1 }),
      away: false,
    })

    bringBack('detached-win')
    await tick()
    assert.deepEqual(closeCalls, [{ id: 'detached-win', end: undefined }])

    const host = document.createElement('div')
    document.body.appendChild(host)
    try {
      reopen('inline-term', 1)
      const s = await terminalFor('inline-term', 1)
      s.view?.mount(host)
      while (s.state !== 'live') await tick()

      closeTerminal('inline-term', 1)
      await tick()
      assert.equal(handleClosed, 1)
      assert.deepEqual(closeCalls, [{ id: 'detached-win', end: undefined }])
    } finally {
      host.remove()
    }
  })
})

describe('terminal view shortcuts on Linux', () => {
  it('attaches Ctrl+Shift+C/V and native paste suppression on non-Mac platforms', async () => {
    const platformDesc = Object.getOwnPropertyDescriptor(navigator, 'platform')
    const uaDesc = Object.getOwnPropertyDescriptor(navigator, 'userAgent')
    Object.defineProperty(navigator, 'platform', { value: 'Linux x86_64', configurable: true })
    Object.defineProperty(navigator, 'userAgent', {
      value: 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15',
      configurable: true,
    })

    const copied: string[] = []
    const typed: string[] = []
    api.clipboardWrite = async text => { copied.push(text) }
    api.clipboardText = async () => 'echo linux-paste'

    const host = document.createElement('div')
    document.body.appendChild(host)
    const view = createView({
      onData: data => { typed.push(data) },
      onResize: () => {},
      onLink: () => {},
      onBell: () => {},
    })
    try {
      view.mount(host)
      const textarea = view.term.textarea
      assert.ok(textarea, 'xterm created input textarea')

      // Ctrl+Shift+C copies selection on Linux.
      view.term.hasSelection = () => true
      view.term.getSelection = () => 'selected-on-linux'
      const copyEv = new KeyboardEvent('keydown', {
        key: 'C', code: 'KeyC', keyCode: 67, ctrlKey: true, shiftKey: true, cancelable: true, bubbles: true,
      })
      textarea.dispatchEvent(copyEv)
      assert.equal(copyEv.defaultPrevented, true, 'Ctrl+Shift+C is handled')
      assert.deepEqual(copied, ['selected-on-linux'])

      // Ctrl+Shift+V pastes once via clipboard and suppresses immediate native paste.
      const pasteKeyEv = new KeyboardEvent('keydown', {
        key: 'V', code: 'KeyV', keyCode: 86, ctrlKey: true, shiftKey: true, cancelable: true, bubbles: true,
      })
      textarea.dispatchEvent(pasteKeyEv)
      assert.equal(pasteKeyEv.defaultPrevented, true, 'Ctrl+Shift+V is handled')
      const nativePaste = new Event('paste', { cancelable: true, bubbles: true })
      view.box.dispatchEvent(nativePaste)
      assert.equal(nativePaste.defaultPrevented, true, 'immediate native paste after Ctrl+Shift+V is suppressed')
      await tick()
      assert.ok(typed.includes('echo linux-paste'), 'pasted text reached terminal input')

      // Bare Ctrl+C is NOT intercepted by commandKey (passes SIGINT through to xterm).
      const bareCtrlC = new KeyboardEvent('keydown', {
        key: 'c', code: 'KeyC', keyCode: 67, ctrlKey: true, shiftKey: false, cancelable: true, bubbles: true,
      })
      textarea.dispatchEvent(bareCtrlC)
      assert.deepEqual(copied, ['selected-on-linux'], 'bare Ctrl+C does not copy')
      assert.ok(typed.includes('\u0003'), 'bare Ctrl+C sends SIGINT to PTY')
    } finally {
      view.dispose()
      host.remove()
      if (platformDesc) Object.defineProperty(navigator, 'platform', platformDesc)
      else Reflect.deleteProperty(navigator, 'platform')
      if (uaDesc) Object.defineProperty(navigator, 'userAgent', uaDesc)
      else Reflect.deleteProperty(navigator, 'userAgent')
    }
  })
})
