/* The computer's keys as the browser in the machine (Firefox on Linux) takes
   them: ⌘ as Ctrl, its shortcuts as theirs there, Option's characters, and the
   window's own shortcuts left to it; and what of the machine's copy reaches the
   computer. */
import './dom.ts'

import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { api } from '../src/shared/api.ts'
import {
  CLICK_COPY_WINDOW_MS, COPY_QUIET_MS, COPY_WINDOW_MS, CopyGate, type Key, type KeyIn, KeyTranslator,
  SWITCH_WINDOW_KEYS, XK, keysymOf,
} from '../src/features/browser/keys.ts'
import { keysFor } from '../src/features/browser/view-keys.ts'

const k = (keysym: number, down: boolean, code?: string): Key => (code ? { keysym, down, code } : { keysym, down })
const tap = (keysym: number, code?: string) => [k(keysym, true, code), k(keysym, false, code)]
const sym = (c: string) => keysymOf(c) ?? 0

function key(key: string, code: string, mods: Partial<KeyIn> = {}): KeyIn {
  return { key, code, meta: false, alt: false, ctrl: false, shift: false, ...mods }
}

/** A translator with ⌘ held. */
function commanded() {
  const t = new KeyTranslator()
  assert.deepEqual(t.down(key('Meta', 'MetaLeft', { meta: true })).keys, [k(XK.ControlL, true, 'ControlLeft')])
  return t
}

describe('keys for the browser in the machine', () => {
  it('⌘ is held as Ctrl, and Ctrl shortcuts go as they are', () => {
    const t = commanded()
    for (const char of 'aztlrfx') {
      const code = `Key${char.toUpperCase()}`
      assert.deepEqual(t.down(key(char, code, { meta: true })).keys, tap(sym(char), code), code)
    }
    // Another layout: the key's place counts.
    assert.deepEqual(t.down(key('с', 'KeyC', { meta: true })).keys, tap(sym('c'), 'KeyC'))
    // ⇧⌘Z: Shift is held already.
    assert.deepEqual(t.down(key('z', 'KeyZ', { meta: true, shift: true })).keys, tap(sym('z'), 'KeyZ'))
    assert.deepEqual(t.up(key('Meta', 'MetaLeft')).keys, [k(XK.ControlL, false, 'ControlLeft')])
  })

  it('copy is marked, paste reads the clipboard first, and Ctrl+V follows', () => {
    const t = commanded()
    assert.equal(t.down(key('c', 'KeyC', { meta: true })).copy, true)
    assert.equal(t.down(key('x', 'KeyX', { meta: true })).copy, true)
    const paste = t.down(key('v', 'KeyV', { meta: true }))
    assert.equal(paste.paste, true)
    assert.deepEqual(paste.keys, [])
    assert.deepEqual(t.pasteKeys(), tap(sym('v'), 'KeyV'))
    t.up(key('Meta', 'MetaLeft'))
    assert.deepEqual(t.pasteKeys(), [k(XK.ControlL, true, 'ControlLeft'), ...tap(sym('v'), 'KeyV'), k(XK.ControlL, false, 'ControlLeft')])
  })

  it('⌘ moves and edits as on the computer', () => {
    const t = commanded()
    const off = (keys: Key[]) => [k(XK.ControlL, false, 'ControlLeft'), ...keys, k(XK.ControlL, true, 'ControlLeft')]
    assert.deepEqual(t.down(key('ArrowLeft', 'ArrowLeft', { meta: true })).keys, off(tap(XK.Home, 'Home')))
    assert.deepEqual(t.down(key('ArrowRight', 'ArrowRight', { meta: true })).keys, off(tap(XK.End, 'End')))
    assert.deepEqual(t.down(key('ArrowUp', 'ArrowUp', { meta: true })).keys, tap(XK.Home, 'Home'))
    assert.deepEqual(t.down(key('ArrowDown', 'ArrowDown', { meta: true })).keys, tap(XK.End, 'End'))
    const alt = (keys: Key[]) => off([k(XK.AltL, true, 'AltLeft'), ...keys, k(XK.AltL, false, 'AltLeft')])
    assert.deepEqual(t.down(key('[', 'BracketLeft', { meta: true })).keys, alt(tap(XK.Left, 'ArrowLeft')))
    assert.deepEqual(t.down(key(']', 'BracketRight', { meta: true })).keys, alt(tap(XK.Right, 'ArrowRight')))
    assert.deepEqual(t.down(key('2', 'Digit2', { meta: true })).keys, alt(tap(sym('2'), 'Digit2')))
    const shifted = [k(XK.ShiftL, false, 'ShiftLeft'), ...tap(XK.PageDown, 'PageDown'), k(XK.ShiftL, true, 'ShiftLeft')]
    assert.deepEqual(t.down(key('}', 'BracketRight', { meta: true, shift: true })).keys, shifted)
  })

  it('the window keeps its own shortcuts', () => {
    const t = commanded()
    for (const code of ['KeyW', 'KeyQ', 'KeyH', 'KeyM', 'Backquote']) {
      const out = t.down(key(code.slice(-1).toLowerCase(), code, { meta: true }))
      assert.deepEqual([out.pass, out.keys], [true, []], code)
    }
    assert.equal(t.down(key('f', 'KeyF', { meta: true, ctrl: true })).pass, true)
  })

  it('⌘ held before the window had the keys still holds Ctrl', () => {
    const t = new KeyTranslator()
    assert.deepEqual(t.down(key('a', 'KeyA', { meta: true })).keys, [k(XK.ControlL, true, 'ControlLeft'), ...tap(sym('a'), 'KeyA')])
    assert.deepEqual(t.releaseAll(), [k(XK.ControlL, false, 'ControlLeft')])
  })

  it('Option types its characters, never itself, and moves by word', () => {
    const t = new KeyTranslator(false, false)
    assert.deepEqual(t.down(key('Alt', 'AltLeft', { alt: true })).keys, [])
    assert.deepEqual(t.down(key('–', 'Minus', { alt: true })).keys, [k(0x01002013, true, 'Minus')])
    assert.deepEqual(t.up(key('–', 'Minus', { alt: true })).keys, [k(0x01002013, false, 'Minus')])
    assert.deepEqual(t.down(key('å', 'KeyA', { alt: true })).keys, [k(0xe5, true, 'KeyA')])
    assert.equal(t.down(key('Dead', 'KeyE', { alt: true })).pass, true)
    assert.deepEqual(t.down(key('é', 'KeyE')).keys, [k(0xe9, true, 'KeyE')])
    const word = (keysym: number, code: string) => [k(XK.ControlL, true, 'ControlLeft'), ...tap(keysym, code), k(XK.ControlL, false, 'ControlLeft')]
    assert.deepEqual(t.down(key('ArrowLeft', 'ArrowLeft', { alt: true })).keys, word(XK.Left, 'ArrowLeft'))
    assert.deepEqual(t.down(key('Backspace', 'Backspace', { alt: true })).keys, word(XK.BackSpace, 'Backspace'))
    assert.deepEqual(t.down(key('Tab', 'Tab', { alt: true })).keys, SWITCH_WINDOW_KEYS)
    assert.deepEqual(
      t.down(key('Tab', 'Tab', { alt: true, shift: true })).keys,
      [k(XK.AltL, true, 'AltLeft'), k(XK.ShiftL, true, 'ShiftLeft'), ...tap(XK.Tab, 'Tab'), k(XK.ShiftL, false, 'ShiftLeft'), k(XK.AltL, false, 'AltLeft')],
    )
    // When Shift is already held inside the translator, Option+Tab does not double-press Shift.
    t.down(key('Shift', 'ShiftLeft', { shift: true }))
    assert.deepEqual(t.down(key('Tab', 'Tab', { alt: true, shift: true })).keys, SWITCH_WINDOW_KEYS)
  })

  it('plain keys are pressed and released with physical codes, and a lost window lets go of all', () => {
    const t = new KeyTranslator()
    assert.deepEqual(t.down(key('Shift', 'ShiftLeft', { shift: true })).keys, [k(XK.ShiftL, true, 'ShiftLeft')])
    assert.deepEqual(t.down(key('A', 'KeyA', { shift: true })).keys, [k(sym('A'), true, 'KeyA')])
    assert.deepEqual(t.down(key('Enter', 'Enter')).keys, [k(XK.Return, true, 'Enter')])
    assert.deepEqual(t.up(key('a', 'KeyA')).keys, [k(sym('A'), false, 'KeyA')])
    assert.deepEqual(t.up(key('x', 'KeyX')).keys, [], 'never pressed here')
    assert.deepEqual(t.releaseAll(), [k(XK.ShiftL, false, 'ShiftLeft'), k(XK.Return, false, 'Enter')])
    assert.equal(keysymOf('\n'), null)
    assert.equal(keysymOf('😀'), 0x0101f600)
  })

  it('on Linux passes Alt through for Back/Forward, Alt+D, Alt+Tab without double-press, and releases on focusout', () => {
    const t = new KeyTranslator(true, true)
    assert.deepEqual(t.down(key('Alt', 'AltLeft', { alt: true })).keys, [k(XK.AltL, true, 'AltLeft')])

    const back = t.down(key('ArrowLeft', 'ArrowLeft', { alt: true }))
    assert.equal(back.pass, false)
    assert.deepEqual(back.keys, [k(XK.Left, true, 'ArrowLeft')])
    assert.deepEqual(t.up(key('ArrowLeft', 'ArrowLeft', { alt: true })).keys, [k(XK.Left, false, 'ArrowLeft')])

    const fwd = t.down(key('ArrowRight', 'ArrowRight', { alt: true }))
    assert.deepEqual(fwd.keys, [k(XK.Right, true, 'ArrowRight')])
    assert.deepEqual(t.up(key('ArrowRight', 'ArrowRight', { alt: true })).keys, [k(XK.Right, false, 'ArrowRight')])

    const addr = t.down(key('d', 'KeyD', { alt: true }))
    assert.deepEqual(addr.keys, [k(sym('d'), true, 'KeyD')])
    assert.deepEqual(t.up(key('d', 'KeyD', { alt: true })).keys, [k(sym('d'), false, 'KeyD')])

    // AltLeft is already held, so Alt+Tab taps only Tab without double-pressing AltL.
    assert.deepEqual(t.down(key('Tab', 'Tab', { alt: true })).keys, tap(XK.Tab, 'Tab'))
    assert.deepEqual(t.releaseAll(), [k(XK.AltL, false, 'AltLeft')])

    // AltRight maps to AltR and releases cleanly on keyup; unheld Alt+Tab still wraps AltL.
    assert.deepEqual(t.down(key('Alt', 'AltRight', { alt: true })).keys, [k(XK.AltR, true, 'AltRight')])
    assert.deepEqual(t.up(key('Alt', 'AltRight')).keys, [k(XK.AltR, false, 'AltRight')])
    assert.deepEqual(t.down(key('Tab', 'Tab', { alt: true })).keys, SWITCH_WINDOW_KEYS)
  })

  it('on macOS keeps Option word movement and forwards embedded ⌘⇧K / ⌘⌥K / ⌘⌥B / unbound ⌘K to Firefox', () => {
    const t = new KeyTranslator(true, false)
    const word = (keysym: number, code: string) => [k(XK.ControlL, true, 'ControlLeft'), ...tap(keysym, code), k(XK.ControlL, false, 'ControlLeft')]
    assert.deepEqual(t.down(key('Alt', 'AltLeft', { alt: true })).keys, [])
    assert.deepEqual(t.down(key('ArrowLeft', 'ArrowLeft', { alt: true })).keys, word(XK.Left, 'ArrowLeft'))
    assert.deepEqual(t.down(key('ArrowRight', 'ArrowRight', { alt: true })).keys, word(XK.Right, 'ArrowRight'))

    // ⌘⇧K (Firefox Web Console): ControlL + ShiftL held, then k tapped.
    assert.deepEqual(t.down(key('Meta', 'MetaLeft', { meta: true })).keys, [k(XK.ControlL, true, 'ControlLeft')])
    assert.deepEqual(t.down(key('Shift', 'ShiftLeft', { meta: true, shift: true })).keys, [k(XK.ShiftL, true, 'ShiftLeft')])
    const consoleChord = t.down(key('K', 'KeyK', { meta: true, shift: true }))
    assert.equal(consoleChord.pass, false)
    assert.deepEqual(consoleChord.keys, tap(sym('k'), 'KeyK'))

    // ⌘⌥K, ⌘⌥B, and unbound ⌘K also reach Firefox when not intercepted by useAppKeys.
    for (const ev of [
      key('˚', 'KeyK', { meta: true, alt: true }),
      key('∫', 'KeyB', { meta: true, alt: true }),
      key('k', 'KeyK', { meta: true }),
    ]) {
      const out = t.down(ev)
      assert.equal(out.pass, false, ev.code)
      assert.deepEqual(out.keys, tap(sym(ev.code.slice(3).toLowerCase()), ev.code), ev.code)
    }
  })
})

/** What `keysFor` needs of noVNC's connection. */
class FakeView extends EventTarget {
  sent: Array<[number, string, boolean]> = []
  sendKey(keysym: number, code: string, down: boolean) {
    this.sent.push([keysym, code, down])
  }
}

describe('the machine’s copy', () => {
  it('reaches the computer only once, right after ⌘C or ⌘X', () => {
    const gate = new CopyGate()
    assert.equal(gate.take(5), false, 'nothing asked: a program in the machine copied')
    gate.ask(10_000)
    assert.equal(gate.take(10_000 + COPY_WINDOW_MS + 1), false, 'too late')
    gate.ask(20_000)
    assert.equal(gate.take(20_100), true)
    assert.equal(gate.take(20_110), false, 'a second copy after the asked one is dropped')
  })

  it('opens no window for a press right after the machine wrote the clipboard by itself', () => {
    const gate = new CopyGate()
    assert.equal(gate.take(9_800), false, 'a program in the machine wrote unasked')
    gate.ask(10_000, CLICK_COPY_WINDOW_MS)
    assert.equal(gate.take(10_050), false, 'its next write does not take the press')
    assert.equal(gate.take(10_600), false, 'it keeps writing')
    gate.ask(11_100, CLICK_COPY_WINDOW_MS)
    assert.equal(gate.take(11_150), false, 'a writer in a loop keeps the gate shut')
    // A page's own copies, clicked twice in a row, still pass: they were asked for.
    gate.ask(20_000, CLICK_COPY_WINDOW_MS)
    assert.equal(gate.take(20_050), true)
    gate.ask(20_300, CLICK_COPY_WINDOW_MS)
    assert.equal(gate.take(20_350), true)
    // A Vault paste's own echo is not an unasked write.
    gate.suppress(true, 30_000)
    assert.equal(gate.take(30_010), false)
    gate.suppress(false, 30_020)
    gate.ask(30_600, CLICK_COPY_WINDOW_MS)
    assert.equal(gate.take(30_650), true)
  })

  it('a press on the page opens a one-shot window long enough for async Copy buttons', () => {
    const gate = new CopyGate()
    assert.equal(CLICK_COPY_WINDOW_MS, 3000)
    gate.ask(100, CLICK_COPY_WINDOW_MS)
    assert.equal(gate.take(100 + CLICK_COPY_WINDOW_MS - 1), true, 'a late async copy still passes')
    gate.ask(10_000, CLICK_COPY_WINDOW_MS)
    assert.equal(gate.take(10_010), true)
    assert.equal(gate.take(11_000), false, 'one-shot: a later guest write in the window is dropped')
    gate.extend(11_100, CLICK_COPY_WINDOW_MS)
    assert.equal(gate.take(11_200), false, 'the release of the same click never reopens a used window')
    gate.ask(20_000, CLICK_COPY_WINDOW_MS)
    gate.extend(20_500, CLICK_COPY_WINDOW_MS)
    assert.equal(gate.take(20_500 + CLICK_COPY_WINDOW_MS), true, 'an unused window lasts from the release')
    gate.ask(30_000, CLICK_COPY_WINDOW_MS)
    assert.equal(gate.take(30_000 + CLICK_COPY_WINDOW_MS + 1), false, 'expired')
    gate.extend(40_000, CLICK_COPY_WINDOW_MS)
    assert.equal(gate.take(40_010), false, 'a release alone never opens the gate')
  })

  it('arms on a primary press, keeps it through the release, ignores empty clears, and passes one copy per click', () => {
    const was = api.browserCopy
    const copied: string[] = []
    api.browserCopy = async text => { copied.push(text) }
    try {
      const screen = document.createElement('div')
      // As noVNC's canvas: events are stopped there and go no higher.
      const canvas = document.createElement('canvas')
      for (const ev of ['pointerdown', 'mousedown', 'pointerup', 'mouseup', 'click']) {
        canvas.addEventListener(ev, e => e.stopPropagation())
      }
      screen.appendChild(canvas)
      const view = new FakeView()
      const stop = keysFor(view as unknown as Parameters<typeof keysFor>[0], screen)
      const copy = (text: string) => view.dispatchEvent(new CustomEvent('clipboard', { detail: { text } }))
      const mouse = (ev: string, button = 0) => canvas.dispatchEvent(new MouseEvent(ev, { bubbles: true, button }))
      copy('a program in the machine copied')
      assert.deepEqual(copied, [], 'nothing asked yet')

      const savedNow = performance.now
      let fakeNow = 100_000
      performance.now = () => fakeNow
      try {
        // Each press arms the gate, and empty clears never burn it.
        for (const ev of ['pointerdown', 'mousedown'] as const) {
          mouse(ev)
          copy('')
          copy(`copied from ${ev}`)
          fakeNow += CLICK_COPY_WINDOW_MS + 10
        }
        assert.deepEqual(copied, ['copied from pointerdown', 'copied from mousedown'])

        // A page that copies on press: the release and click of the same press
        // never let a second (guest) write through.
        mouse('pointerdown'); mouse('mousedown')
        fakeNow += 30
        copy('copied on press')
        mouse('pointerup'); mouse('mouseup'); mouse('click')
        fakeNow += 500
        copy('a guest program wrote after the copy')
        assert.deepEqual(copied.slice(2), ['copied on press'])
        fakeNow += CLICK_COPY_WINDOW_MS + 10

        // Non-primary presses (right-click) do not arm the gate.
        for (const ev of ['pointerdown', 'mousedown', 'pointerup', 'mouseup'] as const) {
          mouse(ev, 2)
          copy(`right-click ${ev}`)
        }
        assert.equal(copied.length, 3)
        fakeNow += COPY_QUIET_MS + 10

        // noVNC setCapture in WKWebView: only mousedown + a re-dispatched mouseup
        // reach the canvas; the release keeps the unused window open.
        mouse('mousedown')
        fakeNow += 2900
        mouse('mouseup')
        fakeNow += 2000
        copy('async JS copy text')
        fakeNow += 100
        copy('late unsolicited write')
        assert.deepEqual(copied.slice(3), ['async JS copy text'])
      } finally {
        performance.now = savedNow
      }

      stop()
      mouse('mousedown')
      copy('after the window stopped')
      assert.equal(copied.length, 4)
    } finally {
      api.browserCopy = was
    }
  })

  it('linux Ctrl+C/X/V syncs clipboard across Latin and Cyrillic layouts and forwards unbound Ctrl+K/Ctrl+,', () => {
    const t = new KeyTranslator(true, true)
    const ev = (key: string, code: string, extra: Partial<KeyIn> = {}): KeyIn => ({
      key, code, meta: false, alt: false, ctrl: true, shift: false, ...extra,
    })

    // Hold Left Ctrl
    t.down(ev('Control', 'ControlLeft'))

    // Ctrl+V (even on Cyrillic layout where key is 'м') triggers host->guest paste.
    const paste = t.down(ev('м', 'KeyV'))
    assert.equal(paste.paste, true)
    assert.equal(paste.pass, false)
    assert.deepEqual(paste.keys, [])
    // While Ctrl is still held, pasteKeys() sends only V down/up.
    assert.deepEqual(t.pasteKeys(), [
      { keysym: 0x76, down: true, code: 'KeyV' },
      { keysym: 0x76, down: false, code: 'KeyV' },
    ])

    // Ctrl+C on Cyrillic layout ('с') arms CopyGate and sends Latin 'c' keysym.
    const copy = t.down(ev('с', 'KeyC'))
    assert.equal(copy.copy, true)
    assert.deepEqual(copy.keys, [{ keysym: 0x63, down: true, code: 'KeyC' }])

    // Unbound Ctrl+K and Ctrl+, (not intercepted by useAppKeys) reach the guest browser.
    const ctrlK = t.down(ev('k', 'KeyK'))
    assert.equal(ctrlK.pass, false)
    assert.deepEqual(ctrlK.keys, [{ keysym: sym('k'), down: true, code: 'KeyK' }])
    const ctrlComma = t.down(ev(',', 'Comma'))
    assert.equal(ctrlComma.pass, false)
    assert.deepEqual(ctrlComma.keys, [{ keysym: sym(','), down: true, code: 'Comma' }])

    // Releasing Ctrl means pasteKeys() wraps V with ControlL press/release.
    t.up(ev('Control', 'ControlLeft', { ctrl: false }))
    assert.equal(t.pasteKeys().length, 4)
  })
})
