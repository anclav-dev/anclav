/* Auto-discovery of local `~/.ssh/config` servers in Settings → Servers:
   initial discovery, 1-click pre-filled AddServerDialog, root onboarding parity,
   manual refresh, post-add/remove auto-refresh, and 5-row pagination. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import {
  api, type DiscoveredSshHostView, type NewServer, type ServerView,
} from '../src/shared/api.ts'
import { ServerSettings } from '../src/features/settings/components/ServerSections.tsx'

const origListServers = api.listServers
const origDiscoverSshServers = api.discoverSshServers
const origOwnKeys = api.ownKeys
const origAddServer = api.addServer
const origRemoveServer = api.removeServer
const origServerRestarts = api.serverRestarts
const origOnServerRestarts = api.onServerRestarts
const origOnServerInstall = api.onServerInstall

afterEach(() => {
  api.listServers = origListServers
  api.discoverSshServers = origDiscoverSshServers
  api.ownKeys = origOwnKeys
  api.addServer = origAddServer
  api.removeServer = origRemoveServer
  api.serverRestarts = origServerRestarts
  api.onServerRestarts = origOnServerRestarts
  api.onServerInstall = origOnServerInstall
})

function makeServer(overrides: Partial<ServerView> = {}): ServerView {
  return {
    id: '0123456789abcdef',
    name: 'hetzner-eu',
    host: '203.0.113.10',
    port: 2222,
    user: 'deploy',
    isRoot: false,
    profiles: [],
    ownKey: 'id_ed25519',
    publicKey: null,
    route: { kind: 'system', hasPassword: false },
    autoStart: true,
    health: { state: 'unchecked', hop: null, reason: null, facts: null, problems: [] },
    usable: false,
    installable: false,
    ...overrides,
  }
}

function setupCommon(servers: ServerView[] = []) {
  api.listServers = async () => servers
  api.ownKeys = async () => ['id_ed25519']
  api.serverRestarts = async () => []
  api.onServerRestarts = () => () => {}
  api.onServerInstall = () => () => {}
}

describe('Settings → Servers: local ~/.ssh/config auto-discovery', () => {
  it('hides Found on this computer when no SSH hosts are discovered', async () => {
    setupCommon([])
    api.discoverSshServers = async () => []

    renderUi(h(ServerSettings))
    await waitFor(() => assert.ok(screen.getByText('Servers')))
    assert.equal(screen.queryByText('Beta'), null)
    assert.ok(screen.getByText(/each profile runs as its own virtual machine; on any other Linux server one profile runs directly/))
    assert.equal(screen.queryByText('Found on this computer'), null)
  })

  it('lists discovered hosts, pre-fills AddServerDialog on 1-click Add, preserves root onboarding, and refreshes', async () => {
    setupCommon([])
    let discovered: DiscoveredSshHostView[] = [
      { alias: 'hetzner-root', host: '203.0.113.10', port: 2222, user: 'root' },
      { alias: 'bare-host', host: '198.51.100.5', port: 22, user: null },
    ]
    let discoverCalls = 0
    api.discoverSshServers = async () => {
      discoverCalls += 1
      return discovered
    }
    const addedPayloads: NewServer[] = []
    api.addServer = async payload => {
      addedPayloads.push(payload)
      discovered = discovered.filter(d => !(d.host === payload.host && d.port === payload.port))
      return makeServer({
        name: payload.name || payload.host,
        host: payload.host,
        port: payload.port,
        user: payload.user,
        isRoot: payload.user === 'root',
      })
    }

    renderUi(h(ServerSettings))
    await waitFor(() => assert.ok(screen.getByText('Found on this computer')))
    assert.ok(screen.getByText('~/.ssh/config'))
    assert.ok(screen.getByText('hetzner-root'))
    assert.ok(screen.getByText('root@203.0.113.10:2222'))
    assert.ok(screen.getByText('bare-host'))
    assert.ok(screen.getByText('198.51.100.5:22'))
    assert.equal(discoverCalls, 1)

    const addButtons = screen.getAllByRole('button', { name: 'Add' })
    await userClick(addButtons[0])

    await waitFor(() => assert.ok(screen.getByPlaceholderText('box.example.net')))
    assert.equal((screen.getByPlaceholderText('Optional label') as HTMLInputElement).value, 'hetzner-root')
    assert.equal((screen.getByPlaceholderText('box.example.net') as HTMLInputElement).value, '203.0.113.10')
    assert.equal((screen.getByPlaceholderText('deploy') as HTMLInputElement).value, 'root')

    // Submit the pre-filled dialog (dialog footer Add button is the last 'Add' button).
    const dialogAdd = screen.getAllByRole('button', { name: 'Add' }).at(-1)!
    await userClick(dialogAdd)

    await waitFor(() => assert.equal(addedPayloads.length, 1))
    assert.equal(addedPayloads[0].name, 'hetzner-root')
    assert.equal(addedPayloads[0].host, '203.0.113.10')
    assert.equal(addedPayloads[0].port, 2222)
    assert.equal(addedPayloads[0].user, 'root')

    // Existing root onboarding button stays intact in AddServerDialog.
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Create anclav user' })))

    // Discovered list refreshed automatically and removed hetzner-root.
    await waitFor(() => assert.equal(discoverCalls, 2))
    assert.ok(screen.getByText('bare-host'))
  })

  it('paginates discovered hosts at 5 rows per page and supports manual refresh', async () => {
    setupCommon([])
    let hosts: DiscoveredSshHostView[] = Array.from({ length: 7 }, (_, i) => ({
      alias: `node-${i + 1}`,
      host: `203.0.113.${i + 1}`,
      port: 22,
      user: 'ops',
    }))
    let discoverCalls = 0
    api.discoverSshServers = async () => {
      discoverCalls += 1
      return hosts
    }

    renderUi(h(ServerSettings))
    await waitFor(() => assert.ok(screen.getByText('node-1')))
    assert.ok(screen.getByText('node-5'))
    assert.equal(screen.queryByText('node-6'), null)
    assert.ok(screen.getByText('1–5 / 7'))

    await userClick(screen.getByRole('button', { name: 'Next page' }))
    await waitFor(() => assert.ok(screen.getByText('node-6')))
    assert.ok(screen.getByText('node-7'))
    assert.equal(screen.queryByText('node-1'), null)
    assert.ok(screen.getByText('6–7 / 7'))

    hosts = [{ alias: 'fresh-box', host: '198.51.100.77', port: 2200, user: 'deploy' }]
    await userClick(screen.getByRole('button', { name: 'Refresh discovered servers' }))
    await waitFor(() => assert.ok(screen.getByText('fresh-box')))
    assert.equal(discoverCalls, 2)
    assert.equal(screen.queryByText('Next page'), null)
  })
})
