/* Several accounts of a harness in one profile (ADR 0037): the account in use
   by its name with who it is signed in to, «Add account» beside «Sign out»
   for one signed in to, a switcher once there are several, and the honest
   line where an account is added. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { act, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { CloneProfileDialog } from '../src/shared/ui/clone-profile-dialog.tsx'
import { api, type HarnessAccountChange, type HarnessRow, type HarnessesView } from '../src/shared/api.ts'
import { HarnessAccess } from '../src/features/profile/HarnessAccess.tsx'
import { activeAccountLine, agentRunning, nextAccountName, runningWayOut } from '../src/features/profile/account-words.ts'
import { CoreError } from '../src/shared/core-errors.ts'
import { toolRows, toolSubtitle } from '../src/features/profile/tool-rows.ts'
import { changeAccounts } from '../src/shared/api-preview-accounts.ts'
import type { Work } from '../src/features/profile/providers-work.ts'

const codex: HarnessRow = {
  id: 'codex', title: 'Codex CLI', version: '0.174.0', installed: '0.174.0', outdated: false, update: 'latest',
  providers: ['openai'], signsIn: true, login: 'codex login', headlessLogin: null, tellsSignIn: true,
  permissionMode: 'ask', updateFailed: null, accountsApart: true, accounts: null,
}
const two = { slots: [{ id: 1, name: 'Personal' }, { id: 2, name: 'Work' }], active: 2 }
const noop = () => {}

describe('harness accounts', () => {
  it('names the next account and puts the one in use before who it is', () => {
    assert.equal(nextAccountName(null), 'Account 2')
    assert.equal(nextAccountName({ slots: [{ id: 1, name: 'Account 2' }], active: 1 }), 'Account 3')
    assert.equal(activeAccountLine(null, 'me@example.com'), 'me@example.com')
    assert.equal(activeAccountLine(two, 'me@example.com · Plus'), 'Work · me@example.com · Plus')
    assert.equal(activeAccountLine(two, null), 'Work')
  })

  it('keeps the core\'s rules in the preview: three at most, the first left in use', () => {
    const row: HarnessRow = { ...codex }
    changeAccounts(row, { do: 'add', first: 'Personal', name: 'Work' })
    assert.deepEqual(row.accounts, two)
    changeAccounts(row, { do: 'add', first: 'x', name: 'Clients' })
    assert.throws(() => changeAccounts(row, { do: 'add', first: 'x', name: 'More' }))
    changeAccounts(row, { do: 'switch', slot: 1 })
    changeAccounts(row, { do: 'leave', all: false })
    assert.deepEqual(row.accounts, { slots: [{ id: 2, name: 'Work' }, { id: 3, name: 'Clients' }], active: 2 })
    changeAccounts(row, { do: 'leave', all: true })
    assert.equal(row.accounts, null)
  })

  it('offers another account to one signed in, and switches between several', async () => {
    const asked: HarnessAccountChange[] = []
    const original = api.changeHarnessAccounts
    api.changeHarnessAccounts = (_id, _h, change) => {
      asked.push(change)
      return Promise.resolve({ harnesses: [] } as unknown as HarnessesView)
    }
    const work: Work = {
      busy: null, failed: () => undefined, harness: noop, key: noop, preset: noop,
      change: (_part, ask) => ask().then(() => true),
    }
    try {
      const one = renderUi(h(HarnessAccess, {
        h: codex, work, profileId: 'p1',
        accounts: { status: 'ready', accounts: [{ id: 'codex', who: 'me@example.com', plan: null }], unreadable: [] },
        onAccounts: noop, onSignIn: noop,
      }))
      assert.ok(screen.queryByRole('button', { name: 'Sign out' }))
      await userClick(screen.getByRole('button', { name: 'Add account' }))
      await waitFor(() => assert.ok(screen.queryByText(/so the services can link them/)))
      one.unmount()

      renderUi(h(HarnessAccess, {
        h: { ...codex, accounts: two }, work, profileId: 'p1',
        accounts: { status: 'ready', accounts: [], unreadable: [] }, onAccounts: noop, onSignIn: noop,
      }))
      assert.ok(screen.queryByText('· Needs a sign-in'), 'the account in use starts the status line')
      assert.equal(screen.queryByRole('button', { name: 'Sign out' }), null, 'nothing to sign out of yet')
      await userClick(screen.getByRole('button', { name: /Work/ }))
      await userClick(await screen.findByRole('menuitemradio', { name: 'Personal' }))
      await waitFor(() => assert.deepEqual(asked, [{ do: 'switch', slot: 1 }]))
    } finally {
      api.changeHarnessAccounts = original
    }
  })

  it('keeps «Sign out» for the account in use and names the one used next', async () => {
    const work: Work = { busy: null, failed: () => undefined, harness: noop, key: noop, preset: noop, change: noop }
    renderUi(h(HarnessAccess, {
      h: { ...codex, accounts: two }, work, profileId: 'p1',
      accounts: { status: 'ready', accounts: [{ id: 'codex', who: 'work@example.com', plan: 'Plus' }], unreadable: [] },
      onAccounts: noop, onSignIn: noop,
    }))
    assert.ok(screen.queryByText('· work@example.com · Plus'))
    await userClick(screen.getByRole('button', { name: 'Sign out' }))
    await waitFor(() => assert.ok(screen.queryByText(
      'Work is removed with its history and settings. New sessions use Personal.',
    )))
  })

  it('names the account in use in the card\'s line and leads a refusal to the sessions', () => {
    const row = toolRows([{ ...codex, accounts: two }], [])[0]
    assert.ok(row)
    assert.equal(
      toolSubtitle(row, [], { status: 'ready', accounts: [{ id: 'codex', who: 'w@example.com', plan: 'Plus' }], unreadable: [] }),
      'Work · w@example.com · Plus',
    )
    assert.equal(
      toolSubtitle(row, [], { status: 'ready', accounts: [], unreadable: ['codex'] }),
      'Work · Could not check',
    )
    assert.equal(
      toolSubtitle(row, [], { status: 'ready', accounts: [], unreadable: [] }),
      'Work · Signs in to its account',
    )
    assert.equal(
      toolSubtitle(row, [], { status: 'stopped' }),
      'Work · Signs in to its account',
    )
    const single = toolRows([codex], [])[0]
    assert.ok(single)
    assert.equal(
      toolSubtitle(single, [], { status: 'stopped' }),
      'Signs in to its account',
    )
    const running = new CoreError({ kind: 'invalid', code: 'accounts', params: { why: 'inUse', harness: 'Codex CLI' } })
    assert.ok(agentRunning(running))
    let shown = false
    runningWayOut(running, () => { shown = true })?.run()
    assert.ok(shown)
    assert.equal(runningWayOut(new CoreError({ kind: 'invalid', code: 'accounts', params: { why: 'full' } }), noop), undefined)
  })

  it('keeps «Clone» off until the agents\' accounts are known', async () => {
    const original = api.harnesses
    let release: (view: HarnessesView) => void = noop
    api.harnesses = () => new Promise(resolve => { release = resolve })
    try {
      renderUi(h(CloneProfileDialog, { open: true, profile: { id: 'p1', name: 'Work' }, onOpenChange: noop }))
      const clone = () => screen.getByRole('button', { name: 'Clone' }) as HTMLButtonElement
      assert.ok(clone().disabled, 'no silent «without the other accounts»')
      await act(async () => { release({ harnesses: [{ ...codex, accounts: two }] } as unknown as HarnessesView) })
      await waitFor(() => assert.ok(!clone().disabled))
      assert.ok(screen.queryByText("Include the AI agents' other accounts"))
    } finally {
      api.harnesses = original
    }
  })

  it('resets account check to loading when reopening «Clone» for the same profile', async () => {
    const original = api.harnesses
    let release: (view: HarnessesView) => void = noop
    let call = 0
    api.harnesses = () => {
      call += 1
      if (call === 1) return Promise.resolve({ harnesses: [codex] } as unknown as HarnessesView)
      return new Promise(resolve => { release = resolve })
    }
    const profile = { id: 'p1', name: 'Work' }
    try {
      const view = renderUi(h(CloneProfileDialog, { open: true, profile, onOpenChange: noop }))
      const clone = () => screen.getByRole('button', { name: 'Clone' }) as HTMLButtonElement
      await waitFor(() => assert.ok(!clone().disabled))
      assert.equal(screen.queryByText("Include the AI agents' other accounts"), null)

      view.rerender(h(CloneProfileDialog, { open: false, profile, onOpenChange: noop }))
      view.rerender(h(CloneProfileDialog, { open: true, profile, onOpenChange: noop }))
      assert.ok(clone().disabled, 'reopening for the same profile must not reuse stale «no»')
      await act(async () => { release({ harnesses: [{ ...codex, accounts: two }] } as unknown as HarnessesView) })
      await waitFor(() => assert.ok(!clone().disabled))
      assert.ok(screen.queryByText("Include the AI agents' other accounts"))
    } finally {
      api.harnesses = original
    }
  })
})
