/* «Check for updates» on a harness (ADR 0011): the installed version against
   the catalog this app carries, and a newer app, which is how newer agents
   arrive; nothing unpinned is fetched. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import { api, type AppUpdateCheck, type HarnessRow, type HarnessesView } from '../src/shared/api.ts'
import { HarnessUpdateCheck } from '../src/features/profile/HarnessUpdateCheck.tsx'
import { updateCheckLine } from '../src/features/profile/harness-update-words.ts'
import type { Work } from '../src/features/profile/providers-work.ts'

const agy: HarnessRow = {
  id: 'antigravity', title: 'Antigravity CLI', version: '1.5.26', installed: '1.5.26', outdated: false,
  update: 'latest', providers: [], signsIn: true, login: 'agy', headlessLogin: null, tellsSignIn: true,
  permissionMode: 'ask', updateFailed: null,
}
const app = (updateAvailable: boolean): AppUpdateCheck => ({
  currentVersion: '0.3.7', latestVersion: updateAvailable ? '0.3.8' : '0.3.7', updateAvailable, releaseUrl: '',
})

describe('harness update check', () => {
  it('says what the catalog has and that newer agents come with the app', () => {
    assert.equal(updateCheckLine({ ...agy, installed: null, update: null }, null), null)
    assert.equal(
      updateCheckLine({ ...agy, installed: '1.5.20', outdated: true, update: 'available' }, app(false)),
      '1.5.26 is available: “Update” installs it',
    )
    assert.equal(
      updateCheckLine({ ...agy, installed: '1.5.26-x', outdated: true, update: 'unknown' }, app(false)),
      '1.5.26-x cannot be compared with 1.5.26, the version anclav installs',
    )
    assert.equal(updateCheckLine(agy, app(false)), 'Up to date. Newer agents come with app updates')
    assert.equal(
      updateCheckLine(agy, app(true)),
      'Newest in this app version. Newer agents come with app updates: anclav 0.3.8 is out',
    )
    assert.equal(updateCheckLine(agy, null), 'Newest in this app version. Could not check for a newer app')
  })

  it('reads the harnesses again and asks about a newer app on a click', async () => {
    const originals = { harnesses: api.harnesses, checkAppUpdate: api.checkAppUpdate }
    const asked: string[] = []
    api.harnesses = id => {
      asked.push(`harnesses:${id}`)
      return Promise.resolve({ harnesses: [agy], providers: [], endpoints: [], claudeCode: null, variables: [] } as HarnessesView)
    }
    api.checkAppUpdate = () => {
      asked.push('app')
      return Promise.resolve(app(true))
    }
    const work: Work = {
      busy: null, failed: () => undefined, harness: () => {}, key: () => {}, preset: () => {},
      change: (_part, ask) => ask().then(() => true),
    }
    try {
      renderUi(h(HarnessUpdateCheck, { h: agy, work, profileId: 'p1' }))
      await userClick(screen.getByRole('button', { name: 'Check for updates' }))
      await waitFor(() => assert.ok(screen.getByRole('status')))
      assert.deepEqual(asked.sort(), ['app', 'harnesses:p1'])
      assert.match(screen.getByRole('status').textContent ?? '', /anclav 0\.3\.8 is out/)
    } finally {
      api.harnesses = originals.harnesses
      api.checkAppUpdate = originals.checkAppUpdate
    }
  })
})
