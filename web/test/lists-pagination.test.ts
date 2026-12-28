/* Consistent pagination (`PaginatedBody` + `PaginationBar`) across Settings and
   Profile list cards: Servers (with focusTarget + onAdded page jump), Snapshots,
   Tool runs, Browser extensions, Ports, Variables, Own models, Blocked hosts,
   Journal requests, and 9-proxy pagination in ProxyLibrarySection. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { fireEvent, h, renderUi, screen, userClick, waitFor, within } from './render.ts'
import { BlockedHostsSection } from '../src/features/profile/BlockedHostsSection.tsx'
import { BrowserAddonsSection } from '../src/features/profile/BrowserAddonsSection.tsx'
import { EndpointsSection } from '../src/features/profile/EndpointsSection.tsx'
import { JournalSection } from '../src/features/profile/JournalSection.tsx'
import { PortsSection } from '../src/features/profile/PortsSection.tsx'
import { SnapshotsSection } from '../src/features/profile/SnapshotsSection.tsx'
import { ToolRunsSection } from '../src/features/profile/ToolRunsSection.tsx'
import { VariablesSection } from '../src/features/profile/VariablesSection.tsx'
import type { Work } from '../src/features/profile/providers-work.ts'
import { ProxyLibrarySection } from '../src/features/settings/components/ProxyLibrarySection.tsx'
import { ServerSettings } from '../src/features/settings/components/ServerSections.tsx'
import {
  api, type BrowserSettingsView, type CoreApi, type HarnessesView, type JournalRow,
  type ProfileDetail, type SavedProxyView, type ServerView, type SnapshotView, type ToolRun,
} from '../src/shared/api.ts'
import { openServerSettings } from '../src/shared/server-update-nav.ts'

const savedApi: Partial<CoreApi> = {
  listProxies: api.listProxies,
  onProxyCheck: api.onProxyCheck,
  listServers: api.listServers,
  discoverSshServers: api.discoverSshServers,
  ownKeys: api.ownKeys,
  addServer: api.addServer,
  checkServer: api.checkServer,
  serverRestarts: api.serverRestarts,
  onServerRestarts: api.onServerRestarts,
  onServerInstall: api.onServerInstall,
  listSnapshots: api.listSnapshots,
  toolRuns: api.toolRuns,
  toolAsks: api.toolAsks,
  onToolAsks: api.onToolAsks,
  onBrowserState: api.onBrowserState,
  onPorts: api.onPorts,
  journalRows: api.journalRows,
}

afterEach(() => { Object.assign(api, savedApi) })

function makeServer(index: number): ServerView {
  return {
    id: `srv-${index}`,
    name: `Server ${String(index).padStart(2, '0')}`,
    host: `203.0.113.${index}`,
    port: 22,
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
  }
}

function makeProxy(index: number): SavedProxyView {
  return {
    id: `px-${index}`,
    name: `Proxy ${String(index).padStart(2, '0')}`,
    kind: 'socks5',
    endpoint: `198.51.100.${index}:1080`,
    hasPassword: false,
    names: 'proxy',
    profileCount: 0,
    profiles: [],
  }
}

const IDLE_WORK: Work = {
  busy: null,
  failed: () => undefined,
  harness: () => {},
  key: () => Promise.resolve(true),
  preset: () => {},
  change: () => Promise.resolve(true),
}

async function baseProfile(overrides: Partial<ProfileDetail> = {}): Promise<ProfileDetail> {
  const base = await api.getProfile('scratch')
  return { ...base, state: 'stopped', location: 'local', encrypted: false, ...overrides }
}

describe('Settings lists pagination', () => {
  it('paginates 6 saved proxies at 5 per page', async () => {
    api.listProxies = async () => Array.from({ length: 6 }, (_, i) => makeProxy(i + 1))
    api.onProxyCheck = () => () => {}

    renderUi(h(ProxyLibrarySection))
    assert.ok(await screen.findByText('1–5 / 6'))
    assert.ok(screen.getByText('Proxy 01'))
    assert.ok(screen.getByText('Proxy 05'))
    assert.equal(screen.queryByText('Proxy 06'), null)

    const nav = screen.getByRole('navigation', { name: 'Proxy pages' })
    await userClick(within(nav).getByRole('button', { name: 'Page 2' }))
    assert.ok(screen.getByText('6–6 / 6'))
    assert.ok(screen.getByText('Proxy 06'))
    assert.equal(screen.queryByText('Proxy 01'), null)
  })

  it('paginates Servers at 5 per page, jumps to focusTarget, and reveals newly added server', async () => {
    const servers = Array.from({ length: 7 }, (_, i) => makeServer(i + 1))
    api.listServers = async () => servers
    api.discoverSshServers = async () => []
    api.ownKeys = async () => ['id_ed25519']
    api.serverRestarts = async () => []
    api.onServerRestarts = () => () => {}
    api.onServerInstall = () => () => {}
    const addedServer = makeServer(8)
    api.addServer = async input => ({ ...addedServer, name: input.name || 'Server 08', host: input.host })
    api.checkServer = async () => addedServer

    // Focus target on page 2 opens page 2 automatically.
    openServerSettings('Server 06')
    const focused = renderUi(h(ServerSettings))
    assert.ok(await screen.findByText('6–7 / 7'))
    assert.ok(screen.getByText('Server 06'))
    assert.equal(screen.queryByText('Server 01'), null)
    focused.unmount()

    // Normal mount starts on page 1, turns pages, and jumps to the page of a newly added server.
    const view = renderUi(h(ServerSettings))
    assert.ok(await screen.findByText('1–5 / 7'))
    assert.ok(screen.getByText('Server 01'))
    assert.equal(screen.queryByText('Server 06'), null)

    const nav = screen.getByRole('navigation', { name: 'Server pages' })
    await userClick(within(nav).getByRole('button', { name: 'Page 2' }))
    assert.ok(screen.getByText('6–7 / 7'))
    assert.ok(screen.getByText('Server 06'))
    assert.equal(screen.queryByText('Server 01'), null)

    await userClick(within(nav).getByRole('button', { name: 'Page 1' }))
    assert.ok(screen.getByText('1–5 / 7'))
    await userClick(screen.getByRole('button', { name: 'Add server' }))
    fireEvent.change(await screen.findByPlaceholderText('box.example.net'), { target: { value: '203.0.113.8' } })
    fireEvent.change(screen.getByPlaceholderText('deploy'), { target: { value: 'deploy' } })
    fireEvent.change(screen.getByPlaceholderText('Optional label'), { target: { value: 'Server 08' } })
    await userClick(screen.getByRole('button', { name: 'Add' }))
    assert.ok(await screen.findByText('6–8 / 8'))
    const body = view.container.querySelector('[data-slot="paginated-body"]') as HTMLElement
    assert.ok(within(body).getByText('Server 08'))
  })
})

describe('Profile lists pagination', () => {
  it('paginates Snapshots and Tool runs at 10 per page', async () => {
    const nowSecs = Math.floor(Date.now() / 1000)
    const snaps: SnapshotView[] = Array.from({ length: 12 }, (_, i) => ({
      id: `snap-${i + 1}`,
      name: `Snap ${i + 1}`,
      createdAtSecs: nowSecs - i * 60,
      encrypted: false,
      sizeBytes: 1024 * 1024,
    }))
    api.listSnapshots = async () => snaps
    const profile = await baseProfile()

    const snapView = renderUi(h(SnapshotsSection, { profile, onChange: () => {} }))
    assert.ok(await screen.findByText('1–10 / 12'))
    assert.ok(screen.getByText('Snap 1'))
    assert.equal(screen.queryByText('Snap 11'), null)
    await userClick(within(screen.getByRole('navigation', { name: 'Snapshot pages' })).getByRole('button', { name: 'Page 2' }))
    assert.ok(screen.getByText('11–12 / 12'))
    assert.ok(screen.getByText('Snap 11'))
    snapView.unmount()

    const runs: ToolRun[] = Array.from({ length: 12 }, (_, i) => ({
      id: `run-${i + 1}`,
      toolName: `cmd-${i + 1}`,
      project: 'proj',
      args: [],
      at: nowSecs - i * 60,
      result: 'succeeded',
      allowedBy: 'once',
    }))
    api.toolRuns = async () => runs
    api.toolAsks = async () => []
    api.onToolAsks = () => () => {}

    renderUi(h(ToolRunsSection, { profileId: 'work' }))
    assert.ok(await screen.findByText('1–10 / 12'))
    assert.ok(screen.getByText('cmd-1'))
    assert.equal(screen.queryByText('cmd-11'), null)
    await userClick(within(screen.getByRole('navigation', { name: 'Tool run pages' })).getByRole('button', { name: 'Page 2' }))
    assert.ok(screen.getByText('11–12 / 12'))
    assert.ok(screen.getByText('cmd-11'))
  })

  it('paginates Browser extensions, Ports, Variables, Own models, and Blocked hosts at 10 per page', async () => {
    api.onBrowserState = () => () => {}
    api.onPorts = () => () => {}

    const addonsView: BrowserSettingsView = {
      settings: {
        width: 1920, height: 1080, os: 'auto', languages: 'auto', timezone: 'auto', geolocation: 'auto',
        auto_geo: true, webrtc: 'auto', noise: { canvas: true, audio: true, text: true },
        webgl: 'auto', fonts: 'auto', cores: 'auto', media: 'auto', voices: 'auto',
        dnt: false, start_pages: [], restore_session: true, theme: 'dark', ublock_enabled: false,
        addons: Array.from({ length: 11 }, (_, i) => ({
          id: `ext-${i + 1}`, name: `Addon ${i + 1}`, version: '1.0', sha256: 'abc', enabled: true,
        })),
      },
      resolved: {
        languages: ['en-US'], timezone: 'UTC', cores: 4, fonts: 80, mics: 1, cams: 0, speakers: 1,
        webgl: null, voices: 0, webrtcIp: null, geoLat: null, geoLon: null,
      },
      findings: [],
      stale: false,
      machineRunning: true,
      browserRunning: false,
      choices: { screens: [[1920, 1080]], fontGroups: ['latin'], webglPairs: [], machineCores: 4, mediaMax: 2 },
      fonts: null,
    }
    const extView = renderUi(h(BrowserAddonsSection, { id: 'p1', view: addonsView, save: () => {}, onView: () => {} }))
    assert.ok(screen.getByText('1–10 / 11'))
    assert.equal(screen.queryByText('Addon 11'), null)
    await userClick(within(screen.getByRole('navigation', { name: 'Extension pages' })).getByRole('button', { name: 'Page 2' }))
    assert.ok(screen.getByText('Addon 11'))
    extView.unmount()

    const profileWithPortsAndBlocked = await baseProfile({
      ports: Array.from({ length: 11 }, (_, i) => ({
        guestPort: 3001 + i, process: `srv-${i + 1}`, hostPort: 3001 + i, pinned: false, listening: true,
      })),
      privacy: {
        presets: [],
        blocked: Array.from({ length: 11 }, (_, i) => ({ name: `h${i + 1}.example`, shown: `h${i + 1}.example` })),
      },
    })
    const portsView = renderUi(h(PortsSection, { profile: profileWithPortsAndBlocked, running: true }))
    assert.ok(screen.getByText('1–10 / 11'))
    assert.equal(screen.queryByText(':3011'), null)
    await userClick(within(screen.getByRole('navigation', { name: 'Port pages' })).getByRole('button', { name: 'Page 2' }))
    assert.ok(screen.getByText(':3011'))
    portsView.unmount()

    const blockedView = renderUi(h(BlockedHostsSection, { profile: profileWithPortsAndBlocked, onChange: () => {} }))
    assert.ok(screen.getByText('1–10 / 11'))
    assert.equal(screen.queryByText('h11.example'), null)
    await userClick(within(screen.getByRole('navigation', { name: 'Blocked host pages' })).getByRole('button', { name: 'Page 2' }))
    assert.ok(screen.getByText('h11.example'))
    blockedView.unmount()

    const harnessesView: HarnessesView = {
      harnesses: [],
      providers: [],
      claudeCode: null,
      variables: Array.from({ length: 11 }, (_, i) => `SECRET_VAR_${i + 1}`),
      endpoints: Array.from({ length: 11 }, (_, i) => ({
        name: `Endpoint ${i + 1}`, kind: 'openai-compatible', url: `https://ep${i + 1}.example/v1`,
        models: ['m1'], hasKey: false, opens: null, blocked: null,
      })),
    }
    const varsView = renderUi(h(VariablesSection, { profileId: 'p1', view: harnessesView, work: IDLE_WORK }))
    assert.ok(screen.getByText('1–10 / 11'))
    assert.equal(screen.queryByText('SECRET_VAR_11'), null)
    await userClick(within(screen.getByRole('navigation', { name: 'Variable pages' })).getByRole('button', { name: 'Page 2' }))
    assert.ok(screen.getByText('SECRET_VAR_11'))
    varsView.unmount()

    renderUi(h(EndpointsSection, { profileId: 'p1', view: harnessesView, blocked: [], work: IDLE_WORK, onAdded: () => {} }))
    assert.ok(screen.getByText('1–10 / 11'))
    assert.equal(screen.queryByText('Endpoint 11'), null)
    await userClick(within(screen.getByRole('navigation', { name: 'Model endpoint pages' })).getByRole('button', { name: 'Page 2' }))
    assert.ok(screen.getByText('Endpoint 11'))
  })

  it('paginates Journal requests at 10 per page and resets to page 1 on search', async () => {
    const rows: JournalRow[] = Array.from({ length: 15 }, (_, i) => ({
      id: i + 1,
      atMs: 1_750_000_000_000 + i * 1000,
      durationMs: 120,
      tool: 'claude-code',
      provider: 'anthropic',
      host: 'api.anthropic.com',
      method: 'POST',
      path: '/v1/messages',
      model: `model-${String(i + 1).padStart(2, '0')}`,
      input: 100,
      output: 50,
      cacheRead: null,
      cacheWrite: null,
      outcome: 'done',
      status: 200,
      stream: false,
      stop: null,
      note: null,
      sent: 100,
      received: 200,
    }))
    api.journalRows = async () => ({
      settings: { on: true, keep: true },
      tunnel: false,
      running: false,
      reading: false,
      rows,
    })

    renderUi(h(JournalSection, { profileId: 'p1', running: false }))
    assert.ok(await screen.findByText('1–10 / 15'))
    // Reversed (newest first): model-15..model-06 on page 1, model-05..model-01 on page 2.
    assert.ok(screen.getByText('model-15'))
    assert.equal(screen.queryByText('model-05'), null)

    const nav = screen.getByRole('navigation', { name: 'Journal pages' })
    await userClick(within(nav).getByRole('button', { name: 'Page 2' }))
    assert.ok(screen.getByText('11–15 / 15'))
    assert.ok(screen.getByText('model-01'))

    fireEvent.change(screen.getByLabelText('Search the journal'), { target: { value: 'model-15' } })
    await waitFor(() => assert.ok(screen.getByText('model-15')))
    assert.equal(screen.queryByRole('navigation', { name: 'Journal pages' }), null)
  })
})
