/* «New profile» on a Direct VPS server that logs in as root (ADR 0032 §6):
   allowed — a warning next to the server choice says the profile will run
   as root and offers «Create anclav user», and «Create» stays enabled; the
   long list of what the mode has is under «More»; a refusal of the core for
   the server is shown beside it, never under the name. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { pickOption, restoreNewProfileApi, setupNewProfileDefaults } from './new-profile-fixtures.ts'
import { NewProfileDialog } from '../src/features/profiles/NewProfileDialog.tsx'
import { api, CoreError, errorMessage, type ServerView } from '../src/shared/api.ts'

const saved = { listServers: api.listServers, setupServerUser: api.setupServerUser }

afterEach(() => {
  Object.assign(api, saved)
  restoreNewProfileApi()
})

function vps(overrides: Partial<ServerView> = {}): ServerView {
  return {
    id: 'srv-vps-1', name: 'vps-eu', host: '203.0.113.20', port: 22, user: 'root', isRoot: true, profiles: [],
    supportsMicroVm: false, supportsDirectHost: true, ownKey: 'id_ed25519', publicKey: null,
    route: { kind: 'system', hasPassword: false }, autoStart: true,
    health: {
      state: 'checked', hop: null, reason: null, problems: ['noKvm'],
      facts: {
        os: 'Linux', machine: 'x86_64', kernel: '6.12.48', supportsCpuIdentity: false, kvm: 'missing', freeGib: 80,
        systemdUser: true, gocryptfs: false, swap: false, part: '0.3.8',
      },
    },
    usable: true, installable: true, ...overrides,
  }
}

async function openOnServer() {
  await act(async () => {
    renderUi(h(NewProfileDialog, { open: true, onOpenChange: () => {}, onCreated: () => {} }))
  })
  await screen.findByText('Auto (4 GB · 4 cores · 64 GB)')
  await pickOption('Location', 'Server')
}

describe('a Direct VPS server that logs in as root', () => {
  it('warns beside the server, offers to make the user, and still allows the profile', async () => {
    setupNewProfileDefaults()
    api.listServers = async () => [vps()]
    const made: string[] = []
    api.setupServerUser = async id => { made.push(id); return vps({ user: 'anclav', isRoot: false }) }
    await openOnServer()

    assert.ok(screen.getByText('“vps-eu” logs in as root, so this profile will run as root on the server. A separate user is safer.'))
    await waitFor(() => assert.equal((screen.getByRole('button', { name: 'Create' }) as HTMLButtonElement).disabled, false, 'root is allowed'))
    assert.equal(screen.queryByText(/SSH user root/), null, 'no jargon under the name')

    await userClick(screen.getByRole('button', { name: 'Create anclav user' }))
    await waitFor(() => assert.deepEqual(made, ['srv-vps-1']))
    await waitFor(() => assert.equal(screen.queryByText(/logs in as root/), null))
    assert.ok(screen.getByText(/This profile runs directly on the server/))
    assert.equal(screen.queryByText(/Vault proxy on this computer/), null, 'the long list waits under «More»')
    await userClick(screen.getByRole('button', { name: 'More' }))
    assert.ok(screen.getByText(/Vault proxy on this computer/))
  })

  it('words the core’s refusal of a login user plainly', () => {
    const err = new CoreError({ kind: 'invalid', code: 'directHostUser', params: { name: 'vps-eu', user: 'operator' } })
    assert.equal(
      errorMessage(err),
      '“vps-eu” logs in as operator, but a Direct VPS profile runs under a separate user. Create that user on the server, or pick another server.',
    )
  })
})
