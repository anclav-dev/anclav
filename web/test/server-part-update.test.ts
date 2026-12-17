/* The server part's version (ADR 0019): «Check for update» instead of a bare
   «Update», «Update to …» only when this app carries a newer part, the same
   offer at the top of the server's fold, and a quiet check by itself when the
   fold opens, at most every few hours. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import { api, type ServerView } from '../src/shared/api.ts'
import { ServerSettings } from '../src/features/settings/components/ServerSections.tsx'
import { forgetPartChecks } from '../src/features/settings/components/use-part-update.ts'

const orig = {
  listServers: api.listServers,
  checkServer: api.checkServer,
  installServer: api.installServer,
  discoverSshServers: api.discoverSshServers,
  serverRestarts: api.serverRestarts,
  onServerRestarts: api.onServerRestarts,
  onServerInstall: api.onServerInstall,
}
afterEach(() => { Object.assign(api, orig); forgetPartChecks() })

function makeServer(overrides: Partial<ServerView> = {}): ServerView {
  return {
    id: 'srv-1', name: 'box', host: '203.0.113.5', port: 22, user: 'anclav', isRoot: false, profiles: [],
    supportsMicroVm: true, supportsDirectHost: false, ownKey: null, publicKey: 'ssh-ed25519 AAAA',
    route: { kind: 'system', hasPassword: false }, autoStart: true,
    health: {
      state: 'checked', hop: null, reason: null, problems: [],
      facts: {
        os: 'Linux', machine: 'x86_64', kernel: '6.12.48', supportsCpuIdentity: false, kvm: 'usable', freeGib: 80,
        systemdUser: true, gocryptfs: true, swap: false, part: '0.3.7+abc',
      },
    },
    usable: true, installable: true, partUpdate: null, ...overrides,
  }
}

function stubPage(server: ServerView, checked: ServerView = server) {
  const checks: string[] = []
  const installs: string[] = []
  api.listServers = async () => [server]
  api.discoverSshServers = async () => []
  api.serverRestarts = async () => []
  api.onServerRestarts = () => () => {}
  api.onServerInstall = () => () => {}
  api.checkServer = async id => { checks.push(id); return checked }
  api.installServer = async id => { installs.push(id); return makeServer({ health: { ...checked.health } }) }
  return { checks, installs }
}

describe('the server part’s version', () => {
  it('offers «Update to …» at the top of the fold only when this app carries a newer part', async () => {
    const newer = makeServer({ partUpdate: '0.3.8+def' })
    const { installs } = stubPage(newer)
    renderUi(h(ServerSettings))
    await userClick(await screen.findByRole('button', { name: 'box' }))
    await userClick(await screen.findByRole('button', { name: 'Update to 0.3.8+def' }))
    await waitFor(() => assert.deepEqual(installs, ['srv-1']))
  })

  it('checks by itself once when the fold opens, then «Check for update» says it is the latest', async () => {
    const { checks } = stubPage(makeServer())
    renderUi(h(ServerSettings))
    const row = await screen.findByRole('button', { name: 'box' })
    await userClick(row)
    await waitFor(() => assert.deepEqual(checks, ['srv-1']), 'a quiet check on open')
    assert.equal(screen.queryByRole('button', { name: /^Update to/ }), null)
    await userClick(row)
    await userClick(row)
    assert.deepEqual(checks, ['srv-1'], 'not again within hours')

    await userClick(await screen.findByRole('button', { name: /System, fixes/ }))
    assert.equal(screen.queryByRole('button', { name: 'Update' }), null, 'no bare «Update»')
    await userClick(screen.getByRole('button', { name: 'Check for update' }))
    await waitFor(() => assert.ok(screen.getByText('Version 0.3.7+abc is installed: it is the latest.')))
    assert.deepEqual(checks, ['srv-1', 'srv-1'])
  })

  it('shows «Update to …» after a check finds an older part there', async () => {
    const { checks } = stubPage(makeServer(), makeServer({ partUpdate: '0.3.8+def' }))
    renderUi(h(ServerSettings))
    await userClick(await screen.findByRole('button', { name: 'box' }))
    await waitFor(() => assert.equal(checks.length, 1))
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Update to 0.3.8+def' })))
    await userClick(await screen.findByRole('button', { name: /System, fixes/ }))
    assert.ok(screen.getByText('Version 0.3.7+abc is installed; 0.3.8+def is available.'))
  })
})
