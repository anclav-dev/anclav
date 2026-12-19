/* Collapsible sections across all Control Hub Overview blocks: Browser,
   Projects (via ControlHubWorkSection), and Connected modules — verifying
   toggle aria-expanded, panel unmount, inline collapsed summary, persistent
   headerAction, and localStorage persistence via STORAGE_KEYS. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { h, renderUi, userClick, waitFor, within } from './render.ts'
import { ControlHubBrowserSection } from '../src/features/profile/ControlHubBrowserSection.tsx'
import { ControlHubModules } from '../src/features/profile/ControlHubModules.tsx'
import { ControlHubWorkSection } from '../src/features/profile/ControlHubWorkSection.tsx'
import { ProjectsSection } from '../src/features/profile/ProjectsSection.tsx'
import type { ProfileView } from '../src/features/profile/profile-view.ts'
import { api, type ProfileDetail, type ProjectView } from '../src/shared/api.ts'
import { readStored, removeStored, STORAGE_KEYS } from '../src/shared/storage.ts'

const noop = () => {}

const saved = {
  browserTabs: api.browserTabs,
  listProjects: api.listProjects,
  machineFolders: api.machineFolders,
  harnesses: api.harnesses,
  onHarnesses: api.onHarnesses,
  listVaultEntries: api.listVaultEntries,
}

afterEach(() => {
  Object.assign(api, saved)
  removeStored(STORAGE_KEYS.profileMetricsCollapsed)
  removeStored(STORAGE_KEYS.profileBrowserCollapsed)
  removeStored(STORAGE_KEYS.profileProjectsCollapsed)
  removeStored(STORAGE_KEYS.profileModulesCollapsed)
})

function sampleProfile(overrides: Partial<ProfileDetail> = {}): ProfileDetail {
  return {
    id: 'ch-collapse-1',
    name: 'Collapse Box',
    state: 'running',
    exit: 'none',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    projects: 1,
    browserCap: 'ready',
    browserOpen: true,
    browserTabs: 3,
    agentsEnabled: true,
    personaEnabled: true,
    vaultEnabled: true,
    components: ['browser'],
    location: 'local',
    runtimeMode: 'micro_vm',
    encrypted: false,
    device: {
      hostname: 'dev-box', user: 'dev', cpu: 'neoverse-n1', timezone: 'UTC', locale: 'en_US.UTF-8',
      mac: '52:54:00:11:22:33', machineId: '11223344556677889900aabbccddeeff', diskSerial: 'disk001',
    },
    resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
    sizes: {
      maxCores: 8, minMemoryMib: 512, maxMemoryMib: 16384, comfortableMemoryMib: 12288,
      minDiskMib: 8192, comfortableDiskMib: 262144, maxDiskMib: 524288,
    },
    exitView: { kind: 'none', hasPassword: false },
    exitPin: { mode: 'off' },
    sshAlias: 'anclav-ch-collapse-1',
    sshConfigEnabled: false,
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

function sampleProject(overrides: Partial<ProjectView> = {}): ProjectView {
  return {
    name: 'app',
    hostPath: '/Users/dev/app',
    guestPath: '/home/dev/work/app',
    ignore: [],
    state: 'synced',
    pending: 0,
    files: 42,
    conflicts: [],
    conflictCount: 0,
    heldBack: [],
    heldBackCount: 0,
    guestKept: [],
    guestKeptCount: 0,
    toReview: [],
    toReviewCount: 0,
    notSynced: 0,
    putBack: 0,
    ...overrides,
  }
}

describe('Control Hub collapsible Overview sections', () => {
  it('collapses and expands Browser, shows standing + tab count inline, and persists across remount', async () => {
    api.browserTabs = async () => ({
      tabs: [{ title: 'Docs', url: 'https://docs.example/', active: true, sleeping: false }],
      total: 3,
    })
    const profile = sampleProfile({ browserOpen: true, browserTabs: 3 })
    const view = renderUi(h(ControlHubBrowserSection, { profile, running: true, onOpen: noop }))

    assert.equal(within(view.container).getByRole('heading', { name: 'Browser' }).textContent, 'Browser')
    const toggle = view.container.querySelector('[data-section-toggle]') as HTMLButtonElement
    assert.equal(toggle.getAttribute('aria-expanded'), 'true')
    assert.ok(view.container.querySelector('[data-browser-state]'))
    assert.equal(view.container.querySelector('[data-section-summary]'), null)

    await userClick(toggle)
    assert.equal(toggle.getAttribute('aria-expanded'), 'false')
    assert.equal(readStored(STORAGE_KEYS.profileBrowserCollapsed), '1')
    assert.equal(view.container.querySelector('[data-browser-state]'), null, 'body unmounts when collapsed')
    assert.equal(view.container.querySelector('[data-slot="settings-group"]'), null)
    assert.equal(view.container.querySelector('[data-section-summary]')?.textContent, 'Running · 3 tabs')
    view.unmount()

    // Remount remembers collapsed state and can expand back.
    const remount = renderUi(h(ControlHubBrowserSection, { profile, running: true, onOpen: noop }))
    const remountToggle = remount.container.querySelector('[data-section-toggle]') as HTMLButtonElement
    assert.equal(remountToggle.getAttribute('aria-expanded'), 'false')
    assert.equal(remount.container.querySelector('[data-browser-state]'), null)
    await userClick(remountToggle)
    assert.equal(readStored(STORAGE_KEYS.profileBrowserCollapsed), '0')
    assert.equal(remountToggle.getAttribute('aria-expanded'), 'true')
    assert.ok(remount.container.querySelector('[data-browser-state]'))
    remount.unmount()
  })

  it('collapses and expands Projects via ControlHubWorkSection, keeps Add project visible, and leaves standalone ProjectsSection non-collapsible', async () => {
    api.listProjects = async () => [sampleProject({ name: 'web' })]
    api.machineFolders = async () => []
    const profile = sampleProfile({ projects: 1 })
    const view = renderUi(h(ControlHubWorkSection, { profile, running: true, onChange: noop }))

    await waitFor(() => assert.ok(view.container.textContent?.includes('web')))
    assert.equal(within(view.container).getByRole('heading', { name: 'Projects' }).textContent, 'Projects')
    const toggle = view.container.querySelector('[data-section-toggle]') as HTMLButtonElement
    assert.equal(toggle.getAttribute('aria-expanded'), 'true')
    assert.ok(within(view.container).getByRole('button', { name: 'Add project' }))

    await userClick(toggle)
    assert.equal(toggle.getAttribute('aria-expanded'), 'false')
    assert.equal(readStored(STORAGE_KEYS.profileProjectsCollapsed), '1')
    assert.equal(view.container.querySelector('[data-slot="settings-group"]'), null, 'Projects card unmounts when collapsed')
    assert.ok(within(view.container).getByRole('button', { name: 'Add project' }), 'Add project stays visible when collapsed')
    assert.equal(view.container.querySelector('[data-section-summary]')?.textContent, 'All synced · 1 project')
    view.unmount()

    // Remount remembers collapsed state and expands back.
    const remount = renderUi(h(ControlHubWorkSection, { profile, running: true, onChange: noop }))
    assert.equal(remount.container.querySelector('[data-slot="settings-group"]'), null)
    await waitFor(() => assert.equal(remount.container.querySelector('[data-section-summary]')?.textContent, 'All synced · 1 project'))
    await userClick(remount.container.querySelector('[data-section-toggle]') as HTMLElement)
    assert.equal(readStored(STORAGE_KEYS.profileProjectsCollapsed), '0')
    assert.ok(remount.container.querySelector('[data-slot="settings-group"]'))
    remount.unmount()

    // Standalone ProjectsSection (default collapsible=false) keeps non-collapsible SettingsSection.
    const standalone = renderUi(h(ProjectsSection, { profileId: profile.id, running: true, onTerminal: noop }))
    assert.equal(standalone.container.querySelector('[data-section-toggle]'), null)
    assert.ok(standalone.container.querySelector('[data-slot="settings-group"]'))
    standalone.unmount()
  })

  it('collapses and expands Connected modules, keeps Manage modules active, shows active summary or None, and persists across remount', async () => {
    api.harnesses = async () => ({ harnesses: [], providers: [], endpoints: [], claudeCode: null, variables: [] })
    api.onHarnesses = () => noop
    api.listVaultEntries = async () => []

    const opened: ProfileView[] = []
    const full = sampleProfile({ agentsEnabled: true, components: ['browser'], browserCap: 'ready', vaultEnabled: true, personaEnabled: true })
    const view = renderUi(h(ControlHubModules, { profile: full, running: true, onOpen: v => opened.push(v) }))

    assert.equal(within(view.container).getByRole('heading', { name: 'Connected modules' }).textContent, 'Connected modules')
    const toggle = view.container.querySelector('[data-section-toggle]') as HTMLButtonElement
    assert.equal(toggle.getAttribute('aria-expanded'), 'true')
    assert.ok(view.container.querySelector('[data-module-row="vault"]'))

    await userClick(toggle)
    assert.equal(toggle.getAttribute('aria-expanded'), 'false')
    assert.equal(readStored(STORAGE_KEYS.profileModulesCollapsed), '1')
    assert.equal(view.container.querySelector('[data-module-row]'), null, 'module rows unmount when collapsed')
    assert.equal(view.container.querySelector('[data-section-summary]')?.textContent, 'AI Agents · Browser · Vault · Device')

    // Header action remains visible and interactive while collapsed.
    await userClick(within(view.container).getByRole('button', { name: /Manage modules/ }))
    assert.deepEqual(opened, ['modules'])
    view.unmount()

    // Remount remembers collapsed state; with zero active modules summary shows None.
    const empty = sampleProfile({ agentsEnabled: false, components: [], browserCap: 'noLayer', vaultEnabled: false, personaEnabled: false })
    const emptyView = renderUi(h(ControlHubModules, { profile: empty, running: false, onOpen: noop }))
    assert.equal(emptyView.container.querySelector('[data-slot="settings-group"]'), null)
    assert.equal(emptyView.container.querySelector('[data-section-summary]')?.textContent, 'None')
    await userClick(emptyView.container.querySelector('[data-section-toggle]') as HTMLElement)
    assert.equal(readStored(STORAGE_KEYS.profileModulesCollapsed), '0')
    assert.ok(emptyView.container.querySelector('[data-slot="settings-group"]'))
    emptyView.unmount()
  })
})
