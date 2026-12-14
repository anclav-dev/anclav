/* The computer's keys as the browser in the machine (Firefox on Linux) takes
   them: ⌘ as Ctrl, its shortcuts as theirs there, Option's characters, and the
   window's own shortcuts left to it; and what of the machine's copy reaches the
   computer. */
import './dom.ts'

import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { api } from '../src/shared/api.ts'
import {
  CLICK_COPY_WINDOW_MS, COPY_SETTLE_MS, COPY_WINDOW_MS, CopyGate, type Key, type KeyIn, KeyTranslator,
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
    const t = new KeyTranslator()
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
})

/** What `keysFor` needs of noVNC's connection. */
class FakeView extends EventTarget {
  sent: Array<[number, string, boolean]> = []
  sendKey(keysym: number, code: string, down: boolean) {
    this.sent.push([keysym, code, down])
  }
}

describe('the machine’s copy', () => {
  it('reaches the computer only right after ⌘C or ⌘X, with a short settle window for paired writes', () => {
    const gate = new CopyGate()
    assert.equal(gate.take(5), false, 'nothing asked: a program in the machine copied')
    gate.ask(100)
    assert.equal(gate.take(100 + COPY_WINDOW_MS + 1), false, 'too late')
    gate.ask(200)
    assert.equal(gate.take(300), true)
    assert.equal(gate.take(300 + COPY_SETTLE_MS), true, 'paired write within settle window passes')
    assert.equal(gate.take(300 + COPY_SETTLE_MS + 1), false, 'expired after settle window')
  })

  it('a click or pointer gesture arms a 3000 ms window for async JS Copy buttons without premature cutoff', () => {
    const gate = new CopyGate()
    assert.equal(CLICK_COPY_WINDOW_MS, 3000)
    gate.ask(100, CLICK_COPY_WINDOW_MS, { settle: false })
    assert.equal(gate.take(200), true, 'intermediate write passes')
    assert.equal(gate.take(200 + COPY_SETTLE_MS + 500), true, 'later async write within 3000 ms still passes')
    assert.equal(gate.take(100 + CLICK_COPY_WINDOW_MS), true, 'write at exact window boundary passes')
    assert.equal(gate.take(100 + CLICK_COPY_WINDOW_MS + 1), false, 'expired after 3000 ms')
  })

  it('arms across pointerdown/mousedown/pointerup/mouseup/click, ignores empty clears, and forwards real text', () => {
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
      copy('a program in the machine copied')
      assert.deepEqual(copied, [], 'nothing asked yet')

      const savedNow = performance.now
      let fakeNow = 10_000
      performance.now = () => fakeNow
      try {
        // Each primary gesture event arms the gate, and empty clears never burn it.
        for (const ev of ['pointerdown', 'mousedown', 'pointerup', 'mouseup'] as const) {
          canvas.dispatchEvent(new MouseEvent(ev, { bubbles: true, button: 0 }))
          copy('')
          copy(`copied from ${ev}`)
          fakeNow += CLICK_COPY_WINDOW_MS + 10
        }
        assert.deepEqual(copied, [
          'copied from pointerdown',
          'copied from mousedown',
          'copied from pointerup',
          'copied from mouseup',
        ])

        // Non-primary mouse/pointer events (right-click) do not arm the gate.
        for (const ev of ['pointerdown', 'mousedown', 'pointerup', 'mouseup'] as const) {
          canvas.dispatchEvent(new MouseEvent(ev, { bubbles: true, button: 2 }))
          copy(`right-click ${ev}`)
        }
        assert.equal(copied.length, 4)

        // Simulates noVNC setCapture in WKWebView: pointerup hits body overlay and click never fires;
        // only mousedown + re-dispatched mouseup reach canvas inside screen.
        canvas.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0 }))
        fakeNow += 40
        canvas.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, button: 0 }))
        fakeNow += 120
        copy('copied under noVNC setCapture')
        assert.equal(copied.at(-1), 'copied under noVNC setCapture')
        fakeNow += CLICK_COPY_WINDOW_MS + 10

        // Click arms 3000 ms gate: intermediate write + delayed async JS copy both pass; after 3000 ms rejected.
        canvas.dispatchEvent(new Event('click', { bubbles: true }))
        fakeNow += 50
        copy('intermediate write')
        fakeNow += 2000
        copy('')
        copy('async JS copy text')
        fakeNow += 1000
        copy('late unsolicited write')
        assert.deepEqual(copied.slice(5), ['intermediate write', 'async JS copy text'])
      } finally {
        performance.now = savedNow
      }

      stop()
      canvas.dispatchEvent(new Event('click', { bubbles: true }))
      copy('after the window stopped')
      assert.equal(copied.length, 7)
    } finally {
      api.browserCopy = was
    }
  })

  it('linux Ctrl+C/X/V syncs clipboard across Latin and Cyrillic layouts and keeps embedded shell shortcuts', () => {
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

    // Embedded shell shortcuts (Ctrl+K, Ctrl+,) pass through to the host window.
    assert.equal(t.down(ev('k', 'KeyK')).pass, true)
    assert.equal(t.down(ev(',', 'Comma')).pass, true)

    // Releasing Ctrl means pasteKeys() wraps V with ControlL press/release.
    t.up(ev('Control', 'ControlLeft', { ctrl: false }))
    assert.equal(t.pasteKeys().length, 4)
  })
})
