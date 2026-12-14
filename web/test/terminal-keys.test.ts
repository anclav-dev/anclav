/* The terminal's ⌘ keys, as in the usual terminal apps, on Latin and non-Latin
   (e.g. Russian) keyboard layouts. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { commandKey, createPasteGuard, runCommandKey, type TerminalCommandTarget } from '../src/features/terminal/keys.ts'

const press = (key: string, code: string, mods: Partial<KeyboardEvent> = {}) =>
  commandKey({ key, code, metaKey: true, ctrlKey: false, altKey: false, shiftKey: false, ...mods })

describe('the terminal\'s ⌘ keys', () => {
  it('handles line movement, clear, copy and paste on Latin and Russian layouts', () => {
    assert.deepEqual(press('ArrowLeft', 'ArrowLeft'), { send: '\u0001' })
    assert.deepEqual(press('ArrowRight', 'ArrowRight'), { send: '\u0005' })
    assert.deepEqual(press('Backspace', 'Backspace'), { send: '\u0015' })
    assert.equal(press('k', 'KeyK'), 'clear')
    assert.equal(press('л', 'KeyK'), 'clear')
    assert.equal(press('c', 'KeyC'), 'copy')
    assert.equal(press('с', 'KeyC'), 'copy')
    assert.equal(press('v', 'KeyV'), 'paste')
    assert.equal(press('м', 'KeyV'), 'paste')
  })

  it('ignores non-⌘ or extra-modifier presses and unrelated keys', () => {
    assert.equal(press('ArrowLeft', 'ArrowLeft', { metaKey: false }), null, 'a plain arrow')
    assert.equal(press('ArrowLeft', 'ArrowLeft', { shiftKey: true }), null)
    assert.equal(press('k', 'KeyK', { ctrlKey: true }), null)
    assert.equal(press('v', 'KeyV', { shiftKey: true }), null)
    assert.equal(press('c', 'KeyC', { altKey: true }), null)
    assert.equal(press('a', 'KeyA'), null)
  })

  it('runs copy and paste cleanly once without pasting after disposal', async () => {
    const pasted: string[] = []
    const copied: string[] = []
    const sent: string[] = []
    let cleared = 0
    let selection = 'echo hello'
    let disposed = false
    const term: TerminalCommandTarget = {
      clear: () => { cleared += 1 },
      hasSelection: () => selection.length > 0,
      getSelection: () => selection,
      paste: text => { pasted.push(text) },
      input: data => { sent.push(data) },
    }
    const io = {
      read: async () => 'cat > file.txt\nhello',
      write: async (text: string) => { copied.push(text) },
    }

    runCommandKey(term, 'clear', io)
    assert.equal(cleared, 1)

    runCommandKey(term, { send: '\u0001' }, io)
    assert.deepEqual(sent, ['\u0001'])

    runCommandKey(term, 'copy', io)
    assert.deepEqual(copied, ['echo hello'])

    // Copy with no selection is a no-op (never overwrites clipboard).
    selection = ''
    runCommandKey(term, 'copy', io)
    assert.deepEqual(copied, ['echo hello'])

    runCommandKey(term, 'paste', io, () => disposed)
    await Promise.resolve()
    assert.deepEqual(pasted, ['cat > file.txt\nhello'])

    // Disposed terminal ignores late clipboard read resolution.
    disposed = true
    runCommandKey(term, 'paste', io, () => disposed)
    await Promise.resolve()
    assert.deepEqual(pasted, ['cat > file.txt\nhello'])

    // Rejected clipboard read is swallowed cleanly without unhandled rejection.
    disposed = false
    runCommandKey(term, 'paste', {
      read: async () => { throw new Error('clipboard denied') },
      write: async () => {},
    }, () => disposed)
    await new Promise(resolve => setTimeout(resolve, 0))
    assert.deepEqual(pasted, ['cat > file.txt\nhello'])
  })

  it('suppresses only the immediate native paste after ⌘V and leaves menu pastes alone', () => {
    let clock = 1000
    const guard = createPasteGuard(() => clock)
    assert.equal(guard.consumeNativePaste(), false, 'unarmed native paste (Edit menu) passes through')

    guard.arm()
    clock = 1040
    assert.equal(guard.consumeNativePaste(), true, 'immediate native paste after ⌘V is suppressed')
    assert.equal(guard.consumeNativePaste(), false, 'one-shot: subsequent paste passes through')

    guard.arm()
    clock = 1300
    assert.equal(guard.consumeNativePaste(), false, 'expired suppression allows later Edit menu paste')
  })
})
