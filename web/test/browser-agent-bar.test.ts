/* The agent bar polls the agent's status fast only while agent control is on
   and its window has focus, slowly while the window is only shown (so control
   turned on elsewhere still shows the bar and Stop), and never while hidden. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, h, renderUi, screen, waitFor } from './render.ts'
import { BrowserAgentBar } from '../src/features/browser/BrowserAgentBar.tsx'
import { api, type AgentBrowserStatus } from '../src/shared/api.ts'

const was = { status: api.browserAgentStatus, onProfiles: api.onProfiles }
const realSetInterval = window.setInterval
const realHasFocus = document.hasFocus.bind(document)

afterEach(() => {
  api.browserAgentStatus = was.status
  api.onProfiles = was.onProfiles
  window.setInterval = realSetInterval
  document.hasFocus = realHasFocus
  Object.defineProperty(document, 'hidden', { value: false, configurable: true })
})

const settle = () => act(async () => { await new Promise(r => setTimeout(r, 20)) })

function setup(enabled: () => boolean, focused: boolean) {
  let asked = 0
  // The bar's own polls (2.5 s and 10 s), run by hand; the test helpers poll faster.
  const polls: Array<{ ms: number; tick: () => void }> = []
  api.browserAgentStatus = async () => {
    asked += 1
    return { enabled: enabled(), paused: false, active: true } as AgentBrowserStatus
  }
  api.onProfiles = () => () => {}
  document.hasFocus = () => focused
  window.setInterval = ((fn: () => void, ms: number) => {
    if (ms !== 2_500 && ms !== 10_000) return realSetInterval(fn, ms)
    polls.push({ ms, tick: fn })
    return realSetInterval(() => {}, 60_000)
  }) as typeof window.setInterval
  return { asked: () => asked, polls }
}

describe('BrowserAgentBar', () => {
  it('shows the bar and Stop in a shown but unfocused window once control is turned on elsewhere', async () => {
    let on = false
    const probe = setup(() => on, false)
    renderUi(h(BrowserAgentBar, { profileId: 'agent-elsewhere' }))
    await waitFor(() => assert.equal(probe.asked(), 1))
    await settle()
    assert.deepEqual(probe.polls.map(p => p.ms), [10_000], 'a slow poll only')
    assert.equal(screen.queryByText('Stop agent'), null)

    on = true
    await act(async () => { probe.polls.at(-1)!.tick() })
    await settle()
    assert.ok(screen.getByText('Stop agent'), 'the bar appears without a click into the window')
    assert.deepEqual(probe.polls.map(p => p.ms), [10_000], 'still slow while the window has no focus')
  })

  it('polls fast while control is on and the window has focus', async () => {
    const probe = setup(() => true, true)
    renderUi(h(BrowserAgentBar, { profileId: 'agent-focused' }))
    await waitFor(() => assert.equal(probe.asked(), 1))
    await settle()
    assert.equal(probe.polls.at(-1)?.ms, 2_500)
    assert.ok(screen.getByText('Stop agent'))
  })

  it('does not ask while the window is hidden', async () => {
    const probe = setup(() => true, true)
    Object.defineProperty(document, 'hidden', { value: true, configurable: true })
    renderUi(h(BrowserAgentBar, { profileId: 'agent-hidden' }))
    await settle()
    assert.equal(probe.asked(), 0)
    assert.deepEqual(probe.polls, [])
    Object.defineProperty(document, 'hidden', { value: false, configurable: true })
    await act(async () => { document.dispatchEvent(new Event('visibilitychange')) })
    await settle()
    assert.equal(probe.asked(), 1, 'shown again: asks at once')
    assert.equal(probe.polls.at(-1)?.ms, 2_500, 'and polls fast while control is on and focused')
  })
})
