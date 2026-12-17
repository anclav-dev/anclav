/* Honest «Could not check» state on agent cards (`ProvidersSection`, `HarnessCard`,
   `HarnessAccess`): a failed or unreadable sign-in check never displays
   «Needs a sign-in», offers inline «Retry», and resets cleanly on profile/state changes. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor, within } from './render.ts'
import {
  api, type HarnessRow, type HarnessesView, type ProfileDetail, type ProviderRow,
} from '../src/shared/api.ts'
import { ProvidersSection } from '../src/features/profile/ProvidersSection.tsx'

const PROVIDERS: ProviderRow[] = [{ id: 'openai', title: 'OpenAI', hasKey: false }]
const CODEX: HarnessRow = {
  id: 'codex', title: 'Codex CLI', version: '0.174.0', installed: '0.174.0', outdated: false, update: 'latest',
  providers: ['openai'], signsIn: true, login: 'codex login', headlessLogin: null, tellsSignIn: true,
  permissionMode: 'ask', updateFailed: null, accountsApart: true, accounts: null,
}
const VIEW: HarnessesView = {
  harnesses: [CODEX], providers: PROVIDERS, endpoints: [], claudeCode: null, variables: [],
}
const noop = () => {}

const saved = {
  harnesses: api.harnesses,
  harnessAccounts: api.harnessAccounts,
  exitReach: api.exitReach,
  onHarnesses: api.onHarnesses,
}

afterEach(() => {
  Object.assign(api, saved)
})

async function profileWith(state: ProfileDetail['state']): Promise<ProfileDetail> {
  const base = await api.getProfile('personal')
  return { ...base, state, privacy: { ...base.privacy, presets: [] } }
}

describe('honest sign-in check states on ProvidersSection', () => {
  it('shows «Could not check» on RPC failure and recovers on inline Retry', async () => {
    let calls = 0
    api.harnesses = () => Promise.resolve(VIEW)
    api.exitReach = () => Promise.resolve({ state: 'none' })
    api.onHarnesses = () => noop
    api.harnessAccounts = () => {
      calls += 1
      if (calls === 1) return Promise.reject(new Error('guest timed out'))
      return Promise.resolve({
        stopped: false,
        accounts: [{ id: 'codex', who: 'work@example.com', plan: 'Plus' }],
        unreadable: [],
      })
    }

    const profile = await profileWith('running')
    renderUi(h(ProvidersSection, { profile, onChange: noop, onNetwork: noop, onSignIn: noop }))

    await waitFor(() => assert.ok(screen.queryByText('Could not check')))
    assert.equal(screen.queryByText('Needs a sign-in'), null)

    const section = screen.getByRole('heading', { name: 'AI Agents' }).closest('section')!
    await userClick(within(section).getByRole('button', { name: 'Codex CLI' }))
    assert.ok(within(section).getAllByText('Could not check sign-in').length >= 1)

    await userClick(within(section).getByRole('button', { name: 'Retry' }))
    await waitFor(() => assert.ok(within(section).queryByText('Signed in')))
    assert.equal(calls, 2)
    assert.equal(within(section).queryByText('Could not check'), null)
  })

  it('shows quiet «Installed» while stopped and checks cleanly once started', async () => {
    let calls = 0
    api.harnesses = () => Promise.resolve(VIEW)
    api.exitReach = () => Promise.resolve({ state: 'none' })
    api.onHarnesses = () => noop
    api.harnessAccounts = () => {
      calls += 1
      return Promise.resolve({ stopped: false, accounts: [], unreadable: ['codex'] })
    }

    const stopped = await profileWith('stopped')
    const view = renderUi(h(ProvidersSection, { profile: stopped, onChange: noop, onNetwork: noop, onSignIn: noop }))
    await waitFor(() => assert.ok(screen.queryByText('Installed')))
    assert.equal(screen.queryByText('Needs a sign-in'), null)
    assert.equal(calls, 0, 'stopped profile does not query guest accounts')

    const running = { ...stopped, state: 'running' as const }
    view.rerender(h(ProvidersSection, { profile: running, onChange: noop, onNetwork: noop, onSignIn: noop }))
    await waitFor(() => assert.ok(screen.queryByText('Could not check')))
    assert.equal(screen.queryByText('Needs a sign-in'), null)
    assert.equal(calls, 1)
  })
})
