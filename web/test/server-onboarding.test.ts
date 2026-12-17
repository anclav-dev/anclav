/* ADR 0019 Phase 8 UI tests: root -> anclav user onboarding in ServerSections,
   hosted profiles list + Remove server guard, ProfileHeader `On <serverName>`,
   and ExitSection server-accurate system exit wording. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import { api, CoreError, errorMessage, type ProfileDetail, type ServerView } from '../src/shared/api.ts'
import { ProfileHeader } from '../src/features/profile/ProfileHeader.tsx'
import { ExitSection } from '../src/features/profile/ExitSection.tsx'
import { ServerSettings } from '../src/features/settings/components/ServerSections.tsx'

const noop = () => {}

const origListServers = api.listServers
const origSetupServerUser = api.setupServerUser
const origListProxies = api.listProxies
const origOnProxyCheck = api.onProxyCheck
const origServerRestarts = api.serverRestarts
const origOnServerRestarts = api.onServerRestarts
const origOnServerInstall = api.onServerInstall
const origCheckServer = api.checkServer

afterEach(() => {
  api.listServers = origListServers
  api.setupServerUser = origSetupServerUser
  api.listProxies = origListProxies
  api.onProxyCheck = origOnProxyCheck
  api.serverRestarts = origServerRestarts
  api.onServerRestarts = origOnServerRestarts
  api.onServerInstall = origOnServerInstall
  api.checkServer = origCheckServer
})

function makeServer(overrides: Partial<ServerView> = {}): ServerView {
  return {
    id: '0123456789abcdef',
    name: 'hetzner-1',
    host: '203.0.113.10',
    port: 22,
    user: 'anclav',
    isRoot: false,
    profiles: [],
    ownKey: 'id_ed25519',
    publicKey: null,
    route: { kind: 'system', hasPassword: false },
    autoStart: true,
    health: {
      state: 'checked',
      hop: null,
      reason: null,
      facts: {
        os: 'Linux',
        machine: 'x86_64',
        kernel: '6.12.48',
        kvm: 'usable',
        freeGib: 120,
        systemdUser: true,
        gocryptfs: true,
        swap: false,
        part: '0.1.0',
      },
      problems: [],
    },
    usable: true,
    installable: true,
    ...overrides,
  }
}

describe('ADR 0019 Phase 8: server onboarding & profile UI polish', () => {
  it('shows On <serverName> in ProfileHeader when stopped and alongside ReachBadge when running', async () => {
    const base = await api.getProfile('personal')
    const localProfile: ProfileDetail = { ...base, id: 'local-hdr', location: 'local', serverName: undefined }
    const localView = renderUi(h(ProfileHeader, {
      profile: localProfile, onChange: noop, onTerminal: noop, onBrowser: noop, onNetwork: noop, onDeleted: noop,
    }))
    assert.equal(screen.queryByText(/On /), null)
    localView.unmount()

    const stoppedServer: ProfileDetail = {
      ...base, id: 'srv-stopped', state: 'stopped', location: 'server', serverName: 'hetzner-1', reach: undefined,
    }
    const stoppedView = renderUi(h(ProfileHeader, {
      profile: stoppedServer, onChange: noop, onTerminal: noop, onBrowser: noop, onNetwork: noop, onDeleted: noop,
    }))
    assert.ok(screen.getByText('On hetzner-1'))
    assert.equal(screen.queryByText('Connected'), null)
    stoppedView.unmount()

    const runningServer: ProfileDetail = {
      ...base, id: 'srv-running', state: 'running', location: 'server', serverName: 'hetzner-1', reach: 'connected',
    }
    renderUi(h(ProfileHeader, {
      profile: runningServer, onChange: noop, onTerminal: noop, onBrowser: noop, onNetwork: noop, onDeleted: noop,
    }))
    assert.ok(screen.getByText('On hetzner-1'))
    assert.ok(screen.getByText('Connected'))
  })

  it('uses server-accurate system exit description in ExitSection for server profiles', async () => {
    api.listProxies = async () => []
    api.onProxyCheck = () => () => {}

    const base = await api.getProfile('personal')
    const serverProfile: ProfileDetail = {
      ...base,
      id: 'srv-exit',
      location: 'server',
      serverName: 'hetzner-1',
      exit: 'system',
      exitView: { kind: 'system', hasPassword: false },
    }
    const srvView = renderUi(h(ExitSection, { profile: serverProfile, onChange: noop }))
    assert.ok(screen.getByText("Sites see the server's IP address and its provider."))
    assert.equal(screen.queryByText("Sites see this computer's IP address and its provider."), null)
    srvView.unmount()

    const localProfile: ProfileDetail = {
      ...base,
      id: 'local-exit',
      location: 'local',
      exit: 'system',
      exitView: { kind: 'system', hasPassword: false },
    }
    renderUi(h(ExitSection, { profile: localProfile, onChange: noop }))
    assert.ok(screen.getByText("Sites see this computer's IP address and its provider."))
  })

  it('shows root user onboarding button and switches login to anclav on click', async () => {
    const rootServer = makeServer({ user: 'root', isRoot: true, usable: false, installable: false })
    const setupCalls: string[] = []
    api.listServers = async () => [rootServer]
    api.serverRestarts = async () => []
    api.onServerRestarts = () => () => {}
    api.onServerInstall = () => () => {}
    api.checkServer = async id => (await api.listServers()).find(s => s.id === id) ?? makeServer()
    api.setupServerUser = async id => {
      setupCalls.push(id)
      return makeServer({ id, user: 'anclav', isRoot: false, usable: true, installable: true })
    }

    renderUi(h(ServerSettings))
    const rowBtn = await screen.findByRole('button', { name: 'hetzner-1' })
    await userClick(rowBtn)
    // Root onboarding is under the server's quiet «More».
    await userClick(await screen.findByRole('button', { name: /System, fixes/ }))
    await waitFor(() => assert.ok(screen.getByText('Connected as root')))
    assert.ok(screen.getByText('root@203.0.113.10:22'))

    await userClick(screen.getByRole('button', { name: 'Create anclav user' }))
    await waitFor(() => assert.equal(screen.queryByText('Connected as root'), null))
    assert.deepEqual(setupCalls, ['0123456789abcdef'])
    assert.ok(screen.getByText('anclav@203.0.113.10:22'))
  })

  it('lists hosted profiles and disables Remove server while profiles live on it', async () => {
    const busyServer = makeServer({ profiles: ['Alpha', 'Beta'] })
    const emptyServer = makeServer({ id: 'fedcba9876543210', name: 'spare', profiles: [] })
    api.listServers = async () => [busyServer, emptyServer]
    api.serverRestarts = async () => []
    api.onServerRestarts = () => () => {}
    api.onServerInstall = () => () => {}
    api.checkServer = async id => (await api.listServers()).find(s => s.id === id) ?? makeServer()

    renderUi(h(ServerSettings))
    // Compact FoldRows show server summaries up front; expand each to inspect details and Remove server guard.
    await userClick(await screen.findByRole('button', { name: 'hetzner-1' }))
    await waitFor(() => assert.ok(screen.getByText('Hosted profiles')))
    const hostedRow = screen.getByText('Hosted profiles').closest('[data-slot="settings-row"]') as HTMLElement
    assert.ok(hostedRow.textContent?.includes('Alpha'))
    assert.ok(hostedRow.textContent?.includes('Beta'))
    assert.ok(screen.getByText('Delete the profiles on this server before removing it.'))
    assert.equal((screen.getByRole('button', { name: 'Remove server' }) as HTMLButtonElement).disabled, true)

    await userClick(screen.getByRole('button', { name: 'spare' }))
    await waitFor(() => assert.equal((screen.getByRole('button', { name: 'Remove server' }) as HTMLButtonElement).disabled, false))
  })

  it('formats creatingUser serverPartFailed errors clearly', () => {
    const err = new CoreError({
      kind: 'failed',
      code: 'serverPartFailed',
      params: { name: 'hetzner-1', step: 'creatingUser', detail: 'must run on Linux' },
    })
    assert.equal(errorMessage(err), 'Could not create the anclav user on “hetzner-1”.')
  })
})
