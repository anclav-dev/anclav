/* Regression test for orphaned terminal PTY/SSH handle cleanup when a terminal
   session is closed while `api.openTerminal` is still in-flight. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import './dom.ts'
import { closeTerminal, terminalFor } from '../src/features/terminal/sessions.ts'
import { api, type TerminalHandle } from '../src/shared/api.ts'

const orig = {
  openTerminal: api.openTerminal,
  terminalSettings: api.terminalSettings,
  terminalGreeting: api.terminalGreeting,
  getProfile: api.getProfile,
}

afterEach(() => {
  Object.assign(api, orig)
  closeTerminal('orphan-prof', 1)
  closeTerminal('orphan-prof', 2)
})

function deferred<T>() {
  let resolve!: (value: T) => void
  const promise = new Promise<T>(r => { resolve = r })
  return { promise, resolve }
}

function makeHandle(onClose: () => void): TerminalHandle {
  return {
    write: async () => {},
    drawn: async () => {},
    resize: async () => {},
    close: async () => { onClose() },
  }
}

describe('terminal session in-flight open cleanup', () => {
  it('closes an orphaned PTY handle if closeTerminal ran while api.openTerminal was in-flight', async () => {
    const opened1 = deferred<{ handle: TerminalHandle; away: boolean }>()
    const opened2 = deferred<{ handle: TerminalHandle; away: boolean }>()
    let openCount = 0
    let closed1 = 0
    let closed2 = 0

    api.terminalSettings = async () => ({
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
      openIn: 'page',
      greeting: false,
    })
    api.terminalGreeting = async () => {}
    api.getProfile = async () => { throw new Error('skip greeting facts') }
    api.openTerminal = async (_id, _cols, _rows, _onEvent, slot) => {
      openCount += 1
      return slot === 2 ? opened2.promise : opened1.promise
    }

    const host = document.createElement('div')
    document.body.appendChild(host)
    try {
      // 1. Live terminal (`away: false`) closed mid-open -> handle.close() must be invoked.
      const s1 = await terminalFor('orphan-prof', 1)
      s1.view?.mount(host)
      while (openCount < 1) await new Promise(r => setTimeout(r, 10))

      closeTerminal('orphan-prof', 1)
      opened1.resolve({ handle: makeHandle(() => { closed1 += 1 }), away: false })
      await new Promise(r => setTimeout(r, 20))
      assert.equal(closed1, 1, 'orphaned non-away handle must be closed on late resolution')

      // 2. Shell already moved to its own window (`away: true`) -> must NOT kill window shell.
      const s2 = await terminalFor('orphan-prof', 2)
      s2.view?.mount(host)
      while (openCount < 2) await new Promise(r => setTimeout(r, 10))

      closeTerminal('orphan-prof', 2)
      opened2.resolve({ handle: makeHandle(() => { closed2 += 1 }), away: true })
      await new Promise(r => setTimeout(r, 20))
      assert.equal(closed2, 0, 'away handle belongs to standalone window and must not be closed')
    } finally {
      host.remove()
    }
  })
})
