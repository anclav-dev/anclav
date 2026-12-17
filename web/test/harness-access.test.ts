/* A harness's «Access» once it is signed in to its account (ADR 0010): who
   to and on what plan in place of «Signed in», and «Sign out», which asks
   first and then has the machine forget the sign-in. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor, within } from './render.ts'
import {
  api, type BrowserCap, type HarnessAccount, type HarnessAccountsView, type HarnessRow,
} from '../src/shared/api.ts'
import type { AccountsCheck } from '../src/features/profile/account-words.ts'
import { HarnessAccess } from '../src/features/profile/HarnessAccess.tsx'
import type { Work } from '../src/features/profile/providers-work.ts'

const codex: HarnessRow = {
  id: 'codex', title: 'Codex CLI', version: '0.174.0', installed: '0.174.0', outdated: false, update: 'latest',
  providers: ['openai'], signsIn: true, login: 'codex login', headlessLogin: null, tellsSignIn: true,
  permissionMode: 'ask', updateFailed: null,
}
const noop = () => {}
const work: Work = { busy: null, failed: () => undefined, harness: noop, key: noop, preset: noop, change: noop }
const ready = (accounts: HarnessAccount[], unreadable: string[] = []): AccountsCheck => ({
  status: 'ready', accounts, unreadable,
})

function access(
  accounts: AccountsCheck,
  onAccounts: (a: HarnessAccountsView) => void = noop,
  browserCap: BrowserCap = 'ready',
  onRetryAccounts?: () => void,
) {
  renderUi(h(HarnessAccess, {
    h: codex, work, profileId: 'p1', accounts, onAccounts, onRetryAccounts, onSignIn: noop, browserCap,
  }))
}

describe('harness access', () => {
  it('explains sign-in options honestly when the profile browser is not installed or unavailable', () => {
    const view = renderUi(h(HarnessAccess, {
      h: codex, work, profileId: 'p1', accounts: ready([]), onAccounts: noop, onSignIn: noop, browserCap: 'notInstalled',
    }))
    assert.ok(screen.queryByText("Enable the profile's browser for isolated sign-in, or use an API key"))
    assert.equal(screen.queryByText("The sign-in opens in the profile's browser"), null)
    view.unmount()

    for (const cap of ['onServer', 'noLayer'] as const) {
      const next = renderUi(h(HarnessAccess, {
        h: codex, work, profileId: 'p1', accounts: ready([]), onAccounts: noop, onSignIn: noop, browserCap: cap,
      }))
      assert.ok(screen.queryByText('Use an API key or copy the sign-in link'))
      assert.equal(screen.queryByText("Enable the profile's browser for isolated sign-in, or use an API key"), null)
      next.unmount()
    }
  })
  it('names the account and its plan in place of «Signed in»', () => {
    access(ready([{ id: 'codex', who: 'chris@example.com', plan: 'Plus' }]))
    assert.ok(screen.queryByText('chris@example.com · Plus'))
    assert.ok(screen.queryByRole('button', { name: 'Sign out' }))
    assert.equal(screen.queryByRole('button', { name: 'Sign in' }), null)
  })

  it('asks to sign in when the machine found no sign-in', () => {
    access(ready([]))
    assert.ok(screen.queryByText('Needs a sign-in'))
    assert.ok(screen.queryByRole('button', { name: 'Sign in' }))
  })

  it('shows honest «Could not check sign-in» with Retry when unreadable or failed', async () => {
    let retried = 0
    access(ready([], ['codex']), noop, 'ready', () => { retried += 1 })
    assert.ok(screen.queryByText('Could not check sign-in'))
    assert.equal(screen.queryByText('Needs a sign-in'), null)
    await userClick(screen.getByRole('button', { name: 'Retry' }))
    assert.equal(retried, 1)
  })

  it('signs out only once confirmed, then shows who is left', async () => {
    const original = api.harnessSignOut
    const asked: string[] = []
    api.harnessSignOut = (id, harness) => {
      asked.push(`${id}:${harness}`)
      return Promise.resolve({ stopped: false, accounts: [], unreadable: [] })
    }
    let left: HarnessAccountsView | null = null
    try {
      access(ready([{ id: 'codex', who: 'chris@example.com', plan: null }]), a => { left = a })
      await userClick(screen.getByRole('button', { name: 'Sign out' }))
      const dialog = await screen.findByRole('alertdialog')
      assert.deepEqual(asked, [], 'nothing before the confirmation')
      await userClick(within(dialog).getByRole('button', { name: 'Sign out' }))
      await waitFor(() => assert.deepEqual(left, { stopped: false, accounts: [], unreadable: [] }))
      assert.deepEqual(asked, ['p1:codex'])
    } finally {
      api.harnessSignOut = original
    }
  })
})
