/* «Agent access» in the Network view and its warning in «Providers»: whether
   the exit lets the agents through, a row per host with a check mark or a
   short reason (ADR 0022). Over the sample core, with the check stubbed. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { h, renderUi, screen, waitFor } from './render.ts'
import { api, type ExitReach, type ReachHost } from '../src/shared/api.ts'
import { AgentAccessSection } from '../src/features/profile/AgentAccessSection.tsx'
import { ProvidersSection } from '../src/features/profile/ProvidersSection.tsx'
import { failingFor, reachReason, reachSummary } from '../src/features/profile/reach-words.ts'

const host = (name: string, outcome: ReachHost['outcome'], harness = 'claude-code'): ReachHost =>
  ({ host: name, port: 443, outcome, harnesses: [harness], endpoints: [] })

const TODAY: ExitReach = {
  state: 'checked',
  hosts: [
    host('api.anthropic.com', 'refused'),
    host('claude.ai', 'open'),
    host('api.openai.com', 'timedOut', 'codex'),
  ],
}

function stubbed(reach: ExitReach | null): () => void {
  const original = api.exitReach
  api.exitReach = () => Promise.resolve(reach)
  return () => { api.exitReach = original }
}

const noop = () => {}

describe('agent access', () => {
  it('words each host and sums the check up', () => {
    assert.equal(reachReason(host('a', 'open'), 'socks5'), null)
    assert.equal(reachReason(host('a', 'refused'), 'socks5'), 'The proxy refuses')
    assert.equal(reachReason(host('a', 'refused'), 'system'), 'Refused')
    assert.equal(reachReason(host('a', 'timedOut'), 'http'), 'Not answering')
    assert.equal(reachReason({ ...host('a', 'exitDown'), why: 'proxyLoginRefused' }, 'http'),
      'The proxy refused the login')
    assert.equal(reachSummary(TODAY), '2 of 3 not reachable')
    assert.equal(reachSummary({ state: 'checked', hosts: [host('a', 'open'), host('b', 'open')] }), 'All 2 reachable')
    assert.equal(reachSummary({ state: 'checked', hosts: [] }), 'No agents installed')
  })

  it('finds the hosts a harness needs that are closed, only from a finished check', () => {
    assert.deepEqual(failingFor(TODAY, 'claude-code').map(h => h.host), ['api.anthropic.com'])
    assert.deepEqual(failingFor(TODAY, 'cursor'), [])
    assert.deepEqual(failingFor({ state: 'checking' }, 'claude-code'), [])
    assert.deepEqual(failingFor(null, 'claude-code'), [])
  })

  it('shows a row per host with a check mark or the reason', async () => {
    const restore = stubbed(TODAY)
    try {
      const profile = await api.getProfile('personal')
      renderUi(h(AgentAccessSection, { profile: { ...profile, exitView: { kind: 'socks5', hasPassword: true } } }))
      await waitFor(() => assert.ok(screen.queryByText('api.anthropic.com')))
      assert.ok(screen.queryByText('claude.ai'))
      assert.ok(screen.queryByText('The proxy refuses'))
      assert.ok(screen.queryByText('Not answering'))
      assert.ok(screen.queryByLabelText('Reachable'))
      assert.ok(screen.queryByText('Check now'))
    } finally {
      restore()
    }
  })

  it('says when nothing was checked yet, and when there is no exit', async () => {
    let restore = stubbed(null)
    try {
      const profile = await api.getProfile('personal')
      renderUi(h(AgentAccessSection, { profile }))
      await waitFor(() => assert.ok(screen.queryByText('Not checked yet')))
    } finally {
      restore()
    }
    restore = stubbed({ state: 'noExit' })
    try {
      const profile = await api.getProfile('scratch')
      renderUi(h(AgentAccessSection, { profile }))
      await waitFor(() => assert.ok(screen.queryByText('Nothing leaves the machine.')))
    } finally {
      restore()
    }
  })

  it('warns on a harness row in «Providers» whose host the exit refuses', async () => {
    const restore = stubbed(TODAY)
    try {
      const profile = await api.getProfile('personal')
      renderUi(h(ProvidersSection, { profile, onChange: noop, onNetwork: noop, onSignIn: noop }))
      await waitFor(() => assert.ok(
        screen.queryByText('The exit does not let it reach api.anthropic.com: the agent cannot work'),
      ))
      assert.ok(screen.queryByText('The exit does not let it reach api.openai.com: the agent cannot work'))
    } finally {
      restore()
    }
  })
})
