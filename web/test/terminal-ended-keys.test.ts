/* Keys typed into a terminal whose shell ended must never reach the next shell
   that the same session connects to (moved to its window and back). */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import './dom.ts'
import { closeTerminal, terminalFor, watchShells } from '../src/features/terminal/sessions.ts'
import { api, type TerminalEvent, type TerminalHandle } from '../src/shared/api.ts'

const orig = {
  openTerminal: api.openTerminal,
  terminalSettings: api.terminalSettings,
  terminalGreeting: api.terminalGreeting,
  getProfile: api.getProfile,
  onTerminalMoved: api.onTerminalMoved,
  onTerminalEnded: api.onTerminalEnded,
}

afterEach(() => {
  Object.assign(api, orig)
  closeTerminal('ended-keys', 1)
})

const tick = () => new Promise(r => setTimeout(r, 20))

describe('an ended terminal', () => {
  it('drops the keys typed into it instead of replaying them into the next shell', async () => {
    let moved: ((change: { id: string; away: boolean }) => void) | null = null
    api.onTerminalMoved = listener => { moved = listener; return () => {} }
    api.onTerminalEnded = () => () => {}
    api.terminalSettings = async () => ({
      fontFamily: null, fontSize: 13, lineHeight: 120, letterSpacing: 0, fontWeight: 400, boldWeight: 700,
      cursorStyle: 'block', cursorBlink: false, theme: 'anclav', scrollback: 1000, copyOnSelect: false,
      optionAsMeta: false, rightClick: 'menu', bell: 'none', confirmClose: false, openIn: 'page', greeting: false,
    })
    api.terminalGreeting = async () => {}
    api.getProfile = async () => { throw new Error('skip greeting facts') }
    const writes: string[][] = []
    const events: Array<(e: TerminalEvent) => void> = []
    api.openTerminal = async (_id, _cols, _rows, onEvent) => {
      const mine: string[] = []
      writes.push(mine)
      events.push(onEvent)
      const handle: TerminalHandle = {
        write: async text => { mine.push(text) },
        drawn: async () => {},
        resize: async () => {},
        close: async () => {},
      }
      return { handle, away: false }
    }
    watchShells()

    const host = document.createElement('div')
    document.body.appendChild(host)
    try {
      const s = await terminalFor('ended-keys', 1)
      s.view?.mount(host)
      while (writes.length < 1 || s.state !== 'live') await tick()
      s.type?.('ls\r')
      await tick()
      assert.deepEqual(writes[0], ['ls\r'], 'a live shell gets its keys')

      events[0]({ kind: 'exit', code: 0 })
      assert.equal(s.state, 'ended')
      s.type?.('\u001b[A\r')
      await tick()

      // The first shell is shown in its own window, then brought back here.
      assert.ok(moved, 'watchShells listens for moves')
      moved!({ id: 'ended-keys', away: true })
      moved!({ id: 'ended-keys', away: false })
      while (writes.length < 2 || s.state !== 'live') await tick()
      await tick()
      assert.deepEqual(writes[0], ['ls\r'], 'nothing more went to the ended shell')
      assert.deepEqual(writes[1], [], 'the keys typed into the ended screen never reach the new shell')
      s.type?.('pwd\r')
      await tick()
      assert.deepEqual(writes[1], ['pwd\r'], 'the new shell gets what is typed now')
    } finally {
      host.remove()
    }
  })
})
