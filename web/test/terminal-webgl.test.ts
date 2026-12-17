/* Only a terminal on the page holds a WebGL context: WebKit caps them and
   each keeps GPU memory, so a screen taken out (another profile, the drawer
   closed) lets its context go and gets a new one when it is put back. */
import './dom.ts'
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { drawWithWebgl, webglWhileShown } from '../src/features/terminal/view.ts'

type FakeAddon = { disposed: number; lose: () => void }

function fakes() {
  const made: FakeAddon[] = []
  const loaded: unknown[] = []
  const term = { loadAddon: (a: unknown) => { loaded.push(a) } }
  const make = () => {
    let lost = () => {}
    const addon = {
      disposed: 0,
      lose: () => lost(),
      dispose() { addon.disposed += 1 },
      onContextLoss(fn: () => void) { lost = fn },
    }
    made.push(addon)
    return addon
  }
  return { made, loaded, gl: webglWhileShown(term as never, make as never) }
}

describe('a terminal screen draws with WebGL only while it is shown', () => {
  it('lets the context go when taken out and makes a new one when put back', () => {
    const { made, loaded, gl } = fakes()
    gl.show()
    gl.show()
    assert.equal(made.length, 1, 'one context while shown')
    assert.equal(loaded.length, 1)
    gl.hide()
    assert.equal(made[0].disposed, 1, 'taken out: its context goes')
    gl.hide()
    assert.equal(made[0].disposed, 1)
    gl.show()
    assert.equal(made.length, 2, 'put back: a new context')
    assert.equal(made[1].disposed, 0)
  })

  it('makes a new context after the old one was lost', () => {
    const { made, gl } = fakes()
    gl.show()
    made[0].lose()
    assert.equal(made[0].disposed, 1)
    gl.hide()
    assert.equal(made[0].disposed, 1, 'a lost one is not let go twice')
    gl.show()
    assert.equal(made.length, 2)
  })

  it('disposes a half-initialized addon when WebGL activation fails', () => {
    let disposed = 0
    const addon = { onContextLoss() {}, dispose() { disposed += 1 } }
    const term = { loadAddon() { throw new Error('no webgl2') } }
    assert.equal(drawWithWebgl(term as never, () => addon as never), null)
    assert.equal(disposed, 1, 'listeners attached before failure must be cleaned up')
  })

  it('makes no WebGL addon where WebGL 2 cannot be had', () => {
    // The test DOM has no WebGL: an addon failing as it loads would leave xterm
    // a hook that throws on the next change of colours.
    const loaded: unknown[] = []
    const term = { loadAddon: (a: unknown) => { loaded.push(a) } }
    assert.equal(drawWithWebgl(term as never), null)
    assert.equal(loaded.length, 0)
  })
})
