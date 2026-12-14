/* AI agents official 3rd module (`Profile::agents_enabled`):
   - `profileNavGroups` & `ProfileNav` hide Providers & Journal when agents are off
   - `ModulesSection` renders the 3rd AI agents card, toggles cleanly without restart,
     and opens its detail view with «Open Providers» (when on) or «Enable AI agents» (when off)
   - `OverviewSection` hides Connect and Providers rows when agents are off
   - `ProfilePage` hides Host Build Bridge on Overview and redirects Providers/Journal
     deep-links cleanly to Overview when agents are off. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { useState } from 'react'
import { act, h, renderUi, screen, userClick, waitFor, within } from './render.ts'
import { ModulesSection } from '../src/features/profile/ModulesSection.tsx'
import { OverviewSection } from '../src/features/profile/OverviewSection.tsx'
import { ProfilePage } from '../src/features/profile/ProfilePage.tsx'
import { ControlHubModules } from '../src/features/profile/ControlHubModules.tsx'
import { MachinesSection } from '../src/features/profiles/OverviewMachines.tsx'
import type { ProfileView } from '../src/features/profile/profile-view.ts'
import { profileNavGroups } from '../src/features/profile/sections.ts'
import { api, type Overview, type ProfileDetail } from '../src/shared/api.ts'

const saved = {
  setAgentsEnabled: api.setAgentsEnabled,
  listProfiles: api.listProfiles,
  getProfile: api.getProfile,
  listProjects: api.listProjects,
  machineEvents: api.machineEvents,
  blockedSince: api.blockedSince,
  harnesses: api.harnesses,
  hostBuildStatus: api.hostBuildStatus,
}

afterEach(() => {
  Object.assign(api, saved)
})

function sampleProfile(overrides: Partial<ProfileDetail> = {}): ProfileDetail {
  return {
    id: 'safe-1',
    name: 'Safe Account',
    state: 'stopped',
    exit: 'none',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    projects: 0,
    browserCap: 'ready',
    personaEnabled: true,
    agentsEnabled: true,
    device: {
      hostname: 'debian-4f1c',
      user: 'sam',
      cpu: 'neoverse-n1',
      timezone: 'UTC',
      locale: 'en_US.UTF-8',
      mac: '52:54:00:3a:91:7e',
      machineId: '6f1d2a9c3b7e4f0a8c5d1e2f3a4b5c6d',
      diskSerial: 'a3f9c2d17e5b40c8961f',
    },
    resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
    sizes: {
      maxCores: 8,
      minMemoryMib: 512,
      maxMemoryMib: 16384,
      comfortableMemoryMib: 12288,
      minDiskMib: 8192,
      comfortableDiskMib: 262144,
      maxDiskMib: 524288,
    },
    exitView: { kind: 'none', hasPassword: false },
    exitPin: { mode: 'off' },
    components: ['browser'],
    sshAlias: 'anclav-safe-1',
    sshConfigEnabled: false,
    location: 'local',
    encrypted: false,
    hostBuildEnabled: false,
    hostBuildMode: 'off',
    stale: false,
    exitChanged: false,
    outdated: false,
    privacy: { presets: [], blocked: [] },
    ports: [],
    ...overrides,
  }
}

describe('AI agents module adaptive navigation and UI', () => {
  it('filters Providers and Journal from profileNavGroups and ControlHubModules when agentsEnabled is false', async () => {
    assert.deepEqual(
      profileNavGroups({ agentsEnabled: true, browserEnabled: true, personaEnabled: true }).map(g => g.map(i => i.id)),
      [['overview', 'providers', 'browser', 'device', 'network', 'system']],
    )
    assert.deepEqual(
      profileNavGroups(false).map(g => g.map(i => i.id)),
      [['overview', 'network', 'system']],
    )

    const summary = sampleProfile({ agentsEnabled: false, components: [], browserCap: 'notInstalled', personaEnabled: false })
    renderUi(h(ControlHubModules, { profile: summary, running: false, onOpen: () => {} }))

    assert.equal(screen.queryByRole('button', { name: /AI Agents/ }), null)
    assert.equal(screen.queryByRole('button', { name: /Isolated Browser/ }), null)
    assert.equal(screen.queryByRole('button', { name: /Device Identity/ }), null)
    assert.equal(screen.queryByRole('button', { name: /Ports/ }), null)
    assert.ok(screen.getAllByRole('button', { name: /Manage modules/ }).length >= 1)
  })

  it('renders AI agents as the 3rd module card, toggles it without restart, and opens Providers from its detail view', async () => {
    const calls: { id: string; enabled: boolean }[] = []
    const openedProviders: number[] = []
    api.listProfiles = async () => []
    api.setAgentsEnabled = async (id, enabled) => {
      calls.push({ id, enabled })
      return sampleProfile({ agentsEnabled: enabled })
    }

    function Harness() {
      const [profile, setProfile] = useState(() => sampleProfile({ agentsEnabled: true }))
      return h(ModulesSection, {
        profile,
        onChange: setProfile,
        onResources: () => {},
        onProviders: () => { openedProviders.push(1) },
      })
    }

    renderUi(h(Harness))

    const agentsCard = screen.getByRole('article', { name: 'AI Agents' })
    assert.ok(screen.getByRole('article', { name: 'Isolated Browser' }))
    assert.ok(screen.getByRole('article', { name: 'Device Identity' }))
    assert.ok(within(agentsCard).getByText('Enabled'))

    await userClick(within(agentsCard).getByRole('button', { name: 'Configure' }))
    assert.ok(screen.getByText('AI Agents are enabled'))
    await userClick(screen.getByRole('button', { name: 'Open AI Agents' }))
    assert.equal(openedProviders.length, 1)

    await userClick(screen.getByRole('switch', { name: 'AI Agents' }))
    await waitFor(() => assert.deepEqual(calls, [{ id: 'safe-1', enabled: false }]))
    assert.ok(await screen.findByText('AI Agents are off'))
    assert.equal(screen.queryByText('Restart the machine now?'), null)

    await userClick(screen.getByRole('button', { name: 'Enable AI Agents' }))
    await waitFor(() => assert.deepEqual(calls, [
      { id: 'safe-1', enabled: false },
      { id: 'safe-1', enabled: true },
    ]))
    assert.ok(await screen.findByText('AI Agents are enabled'))
  })

  it('hides Connect, Providers, and empty Projects on OverviewSection when agentsEnabled is false, keeping Projects when projects exist', async () => {
    api.blockedSince = async () => ({ count: 0 })
    api.listProjects = async () => []

    const view = renderUi(h(OverviewSection, { profile: sampleProfile({ agentsEnabled: false, projects: 0 }) }))
    await act(async () => {})
    assert.ok(screen.getByText('Machine'))
    assert.ok(screen.getByText('Where you are online'))
    assert.ok(screen.queryByText('Projects') === null, 'empty Projects row hidden when agents are off')
    assert.ok(screen.queryByText('Connect') === null)
    assert.ok(screen.queryByText('anclav-safe-1') === null)
    assert.ok(screen.queryByText('Providers') === null)

    await act(async () => {
      view.rerender(h(OverviewSection, { profile: sampleProfile({ agentsEnabled: false, projects: 1 }) }))
    })
    assert.ok(screen.getByText('Projects'), 'Projects row remains visible when synced projects exist')
  })

  it('redirects Providers/Journal to Overview and hides Host Build Bridge and empty ProjectsSection when agentsEnabled is false', async () => {
    const profile = sampleProfile({ agentsEnabled: false, projects: 0 })
    api.getProfile = async () => profile
    api.listProjects = async () => []
    api.machineEvents = async () => []
    api.blockedSince = async () => ({ count: 0 })
    api.hostBuildStatus = async () => { throw new Error('HostBuildSection must not mount when agents are off') }

    const views: { view: ProfileView; replace: boolean | undefined }[] = []
    function Harness() {
      const [view, setView] = useState<ProfileView>('providers')
      return h(ProfilePage, {
        id: profile.id,
        view,
        onView: (next, opts) => {
          views.push({ view: next, replace: opts?.replace })
          setView(next)
        },
        onDeleted: () => {},
      })
    }

    renderUi(h(Harness))
    await waitFor(() => assert.deepEqual(views, [{ view: 'overview', replace: true }]))
    assert.ok(await screen.findByText('Network'))
    assert.equal(screen.queryByText('Host build bridge'), null)
    assert.equal(screen.queryByText('Quick editors'), null)
    assert.equal(screen.queryByText('No projects yet'), null)
    assert.equal(screen.queryByRole('button', { name: 'Add project' }), null)
  })

  it('redirects disabled browser and device views cleanly to modules with replaceState', async () => {
    const profile = sampleProfile({ agentsEnabled: true, components: [], browserCap: 'notInstalled', personaEnabled: false })
    api.getProfile = async () => profile
    api.listProjects = async () => []
    api.machineEvents = async () => []
    api.blockedSince = async () => ({ count: 0 })

    const views: { view: ProfileView; replace: boolean | undefined }[] = []
    function Harness({ initial }: { initial: ProfileView }) {
      const [view, setView] = useState<ProfileView>(initial)
      return h(ProfilePage, {
        id: profile.id,
        view,
        onView: (next, opts) => {
          views.push({ view: next, replace: opts?.replace })
          setView(next)
        },
        onDeleted: () => {},
      })
    }

    const rendered = renderUi(h(Harness, { initial: 'device' }))
    await waitFor(() => assert.deepEqual(views, [{ view: 'modules', replace: true }]))
    rendered.unmount()

    views.length = 0
    renderUi(h(Harness, { initial: 'browser' }))
    await waitFor(() => assert.deepEqual(views, [{ view: 'modules', replace: true }]))
  })

  it('hides harness icons and harness update notes on MachinesSection when agentsEnabled is false', () => {
    const safe = sampleProfile({ id: 'safe-1', name: 'Safe Account', agentsEnabled: false })
    const coder = sampleProfile({ id: 'coder-1', name: 'Coder Box', agentsEnabled: true })
    const overview: Overview = {
      profiles: [
        {
          id: safe.id, days: [], blockedBy: [],
          harnesses: [{ id: 'claude-code', title: 'Claude Code' }], updates: 2, checked: false, leak: false,
        },
        {
          id: coder.id, days: [], blockedBy: [],
          harnesses: [{ id: 'codex', title: 'Codex' }], updates: 1, checked: false, leak: false,
        },
      ],
      disk: { profiles: 0, images: 0 },
    }

    const { container } = renderUi(h(MachinesSection, {
      profiles: [safe, coder],
      folders: [],
      overview,
      stats: null,
      addresses: {},
      now: Math.floor(Date.now() / 1000),
      sort: 'name',
      onSort: () => {},
      onOpen: () => {},
      onNew: () => {},
    }))

    assert.ok(container.querySelector('svg[fill="#D97757"]') === null, 'Claude harness mark hidden when agents off')
    assert.ok(screen.queryByText('2 AI agent updates') === null)
    assert.ok(container.querySelector('svg[viewBox="100 100 411 411"]'), 'Codex harness mark shown when agents on')
    assert.ok(screen.getByText('1 AI agent update'))
  })
})
