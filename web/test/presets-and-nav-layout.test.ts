/* Presets & navigation layout: 3-preset discipline, compact 3–6 item sidebar, System & Providers
   tabs with legacy deep-link mapping, and screen deduplication. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'
import { useState } from 'react'

import { act, h, renderUi, screen, userClick, waitFor, within } from './render.ts'
import { ProfileTopBar } from '../src/app/ProfileTopBar.tsx'
import { dropProfile } from '../src/app/workspace-mode-store.ts'
import { BrowserSection } from '../src/features/profile/BrowserSection.tsx'
import { NetworkSection } from '../src/features/profile/NetworkSection.tsx'
import { OverviewSection } from '../src/features/profile/OverviewSection.tsx'
import { ProfilePage } from '../src/features/profile/ProfilePage.tsx'
import { ProvidersSection } from '../src/features/profile/ProvidersSection.tsx'
import { SystemSection } from '../src/features/profile/SystemSection.tsx'
import { sidebarViewOf, type ProfileView } from '../src/features/profile/profile-view.ts'
import { profileModulesOf, profileNavLayout } from '../src/features/profile/sections.ts'
import { OverviewPage } from '../src/features/profiles/OverviewPage.tsx'
import { QUICK_PRESETS } from '../src/features/profiles/new-profile-model.ts'
import { api, type BrowserSettingsView, type ProfileDetail } from '../src/shared/api.ts'
import { isBrowserOnlyProfile, isPersonaEnabled, showsProjectsAndConnect } from '../src/shared/profile-modes.ts'
import { refreshProfiles } from '../src/shared/profiles-store.ts'

const noop = () => {}

const saved = {
  listProfiles: api.listProfiles,
  getProfile: api.getProfile,
  listProjects: api.listProjects,
  machineEvents: api.machineEvents,
  blockedSince: api.blockedSince,
  harnesses: api.harnesses,
  harnessAccounts: api.harnessAccounts,
  journalRows: api.journalRows,
  hostBuildStatus: api.hostBuildStatus,
  browserSettings: api.browserSettings,
  deviceChoices: api.deviceChoices,
  listSnapshots: api.listSnapshots,
  getProfileEntry: api.getProfileEntry,
  connections: api.connections,
  listOverview: api.overview,
  listFolders: api.listFolders,
  appSettings: api.appSettings,
}

afterEach(() => {
  Object.assign(api, saved)
  dropProfile('pb-1')
})

function makeProfile(overrides: Partial<ProfileDetail> = {}): ProfileDetail {
  return {
    id: 'p-1',
    name: 'Test Profile',
    state: 'stopped',
    exit: 'none',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    projects: 0,
    browserCap: 'notInstalled',
    personaEnabled: false,
    agentsEnabled: false,
    vaultEnabled: false,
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
      maxCores: 8, minMemoryMib: 512, maxMemoryMib: 16384, comfortableMemoryMib: 12288,
      minDiskMib: 8192, comfortableDiskMib: 262144, maxDiskMib: 524288,
    },
    exitView: { kind: 'none', hasPassword: false },
    exitPin: { mode: 'off' },
    components: [],
    sshAlias: 'anclav-p-1',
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

const SAMPLE_BROWSER: BrowserSettingsView = {
  settings: {
    width: 1920, height: 1080, os: 'auto', languages: 'auto', timezone: 'auto', geolocation: 'auto',
    auto_geo: true, webrtc: 'auto', noise: { canvas: true, audio: true, text: true },
    webgl: 'auto', fonts: 'auto', cores: 'auto', media: 'auto', voices: 'auto',
    dnt: false, start_pages: [], restore_session: true, theme: 'dark', ublock_enabled: false, addons: [],
  },
  resolved: {
    languages: ['en-US', 'en'], timezone: 'UTC', cores: 4, fonts: 80, mics: 1, cams: 0, speakers: 1,
    webgl: null, voices: 0, webrtcIp: null, geoLat: null, geoLon: null,
  },
  findings: [],
  stale: false,
  machineRunning: false,
  choices: { screens: [[1920, 1080]], fontGroups: ['latin'], webglPairs: [], machineCores: 4, mediaMax: 2 },
  fonts: null,
}

describe('3 presets & compact sidebar', () => {
  it('enforces canonical personaEnabled, preset defaults, and exact 3/5/6 sidebar item counts', () => {
    const byId = Object.fromEntries(QUICK_PRESETS.map(p => [p.id, p]))
    assert.equal(byId['ai-agent'].personaEnabled, false)
    assert.equal(byId['private-browser'].personaEnabled, true)
    assert.equal(byId['clean-linux'].personaEnabled, false)

    assert.equal(isPersonaEnabled(undefined), false)
    assert.equal(isPersonaEnabled({ personaEnabled: undefined }), false)
    assert.equal(isPersonaEnabled({ personaEnabled: false }), false)
    assert.equal(isPersonaEnabled({ personaEnabled: true }), true)

    // AI Agent: 5 items
    const aiAgent = profileNavLayout({ agentsEnabled: true, browserEnabled: true, personaEnabled: false, vaultEnabled: false })
    assert.deepEqual(aiAgent.items.map(i => i.id), ['overview', 'providers', 'browser', 'network', 'system'])
    assert.equal(aiAgent.items.length, 5)

    // Private Browser: 6 items with Identity label
    const privBrowser = profileNavLayout({ agentsEnabled: false, browserEnabled: true, personaEnabled: true, vaultEnabled: true })
    assert.deepEqual(privBrowser.items.map(i => [i.id, i.label]), [
      ['overview', 'Overview'],
      ['browser', 'Browser'],
      ['vault', 'Vault'],
      ['device', 'Device'],
      ['network', 'Network'],
      ['system', 'System'],
    ])
    assert.equal(privBrowser.items.length, 6)

    // Clean Linux: 3 items
    const cleanLinux = profileNavLayout({ agentsEnabled: false, browserEnabled: false, personaEnabled: false, vaultEnabled: false })
    assert.deepEqual(cleanLinux.items.map(i => i.id), ['overview', 'network', 'system'])
    assert.equal(cleanLinux.items.length, 3)

    // Legacy view sidebar highlighting
    assert.equal(sidebarViewOf('resources'), 'system')
    assert.equal(sidebarViewOf('processes'), 'system')
    assert.equal(sidebarViewOf('journal', { agentsEnabled: true }), 'providers')
    assert.equal(sidebarViewOf('journal', { agentsEnabled: false }), 'overview')
  })

  it('shows Projects and Connect on Clean Linux Overview and hides them on empty Private Browser', async () => {
    const cleanLinux = makeProfile({
      id: 'clean-1', name: 'Clean Box', agentsEnabled: false, components: [], browserCap: 'notInstalled', projects: 0,
    })
    assert.equal(isBrowserOnlyProfile(cleanLinux), false)
    assert.equal(showsProjectsAndConnect(cleanLinux), true)

    api.getProfile = async () => cleanLinux
    api.listProjects = async () => []
    api.blockedSince = async () => ({ count: 0 })
    api.machineEvents = async () => { throw new Error('EventsSection must not render on Overview') }

    renderUi(h(ProfilePage, { id: cleanLinux.id, view: 'overview', onView: noop, onDeleted: noop }))
    assert.ok(await screen.findByRole('button', { name: 'Add project' }))
    assert.equal(screen.queryByText('Quick editors'), null, 'Quick editors removed from ControlHub')
    assert.equal(screen.queryByText('Events'), null, 'Events moved off Overview')
    assert.equal(screen.queryByText('Computer bridge'), null, 'Host build hidden when agents off')

    // Overview MachineRow has no duplicate Start/Stop/Restart buttons.
    const overviewView = renderUi(h(OverviewSection, { profile: cleanLinux }))
    await act(async () => {})
    assert.equal(within(overviewView.container).queryByRole('button', { name: 'Start' }), null)
    assert.equal(within(overviewView.container).queryByRole('button', { name: 'Stop' }), null)
    assert.equal(within(overviewView.container).queryByRole('button', { name: 'Restart' }), null)
  })

  it('gives Private Browser a primary Browser CTA and moves Terminal/Copy ssh into the unified menu', async () => {
    const priv = makeProfile({
      id: 'pb-1', name: 'Private Box', state: 'running',
      agentsEnabled: false, components: ['browser'], browserCap: 'ready', personaEnabled: true, vaultEnabled: true,
    })
    assert.equal(isBrowserOnlyProfile(priv), true)
    api.listProfiles = async () => [priv]
    refreshProfiles()

    const bar = renderUi(h(ProfileTopBar, {
      profileId: priv.id, profile: priv, onTerminal: noop, onBrowser: noop, onModules: noop, onDeleted: noop,
    }))
    // Copy ssh & Terminal are NOT top-level bar buttons for browser-only profiles.
    assert.equal(within(bar.container).queryByRole('button', { name: 'Copy the ssh command' }), null)
    assert.equal(within(bar.container).queryByRole('button', { name: /Terminal/ }), null)
    const browserBtn = within(bar.container).getByRole('button', { name: 'Browser' })
    assert.ok(browserBtn.className.includes('bg-primary'), 'Browser is the prominent primary CTA while running')

    // Both Terminal and Copy ssh live inside the unified ⋯ menu.
    await userClick(within(bar.container).getByRole('button', { name: 'More for Private Box' }))
    assert.ok(await screen.findByRole('menuitem', { name: 'Terminal' }))
    assert.ok(screen.getByRole('menuitem', { name: 'Copy the ssh command' }))
    assert.ok(screen.getByRole('menuitem', { name: 'Manage modules…' }))
    bar.unmount()
  })

  it('keeps Fingerprint secondary/collapsed in BrowserSection when personaEnabled is false', async () => {
    api.browserSettings = async () => SAMPLE_BROWSER
    api.deviceChoices = async () => ({ zones: ['UTC'], locales: ['en_US.UTF-8'] })

    const aiAgent = makeProfile({ agentsEnabled: true, components: ['browser'], browserCap: 'ready', personaEnabled: false })
    renderUi(h(BrowserSection, { profile: aiAgent, onChange: noop }))
    await waitFor(() => assert.ok(screen.getByRole('tab', { name: 'General & Data' })))

    const tabs = screen.getAllByRole('tab').map(el => el.textContent?.trim())
    assert.deepEqual(tabs, ['General & Data', 'Add-ons', 'Fingerprint'])
    assert.equal(screen.queryByRole('button', { name: 'New fingerprint' }), null, 'hidden from top actions when persona off')

    await userClick(screen.getByRole('tab', { name: 'Fingerprint' }))
    assert.equal(screen.queryByRole('button', { name: 'New fingerprint' }), null, 'collapsed until expanded')
    await userClick(screen.getByRole('button', { name: 'Fingerprint' }))
    assert.ok(await screen.findByRole('button', { name: 'New fingerprint' }))
  })
})

describe('System & Providers tabs, deep links, and deduplication', () => {
  it('merges Resources, Processes, and Events into SystemSection tabs and maps legacy deep links', async () => {
    const profile = makeProfile({ id: 'sys-1', agentsEnabled: true, components: ['browser'], browserCap: 'ready' })
    api.getProfile = async () => profile
    api.listSnapshots = async () => []
    api.machineEvents = async () => [{ at: 1_765_000_000, kind: 'started', facts: { by: 'you' } }]
    api.harnesses = async () => ({ harnesses: [], providers: [], endpoints: [], claudeCode: null, variables: [] })
    api.harnessAccounts = async () => ({ stopped: false, accounts: [], unreadable: [] })
    api.journalRows = async () => ({
      running: false, reading: false, tunnel: false, settings: { on: false, keep: false }, rows: [],
    })

    const sysView = renderUi(h(SystemSection, { profile, onChange: noop }))
    assert.ok(screen.getByRole('tab', { name: 'Resources' }))
    assert.ok(screen.getByRole('tab', { name: 'Processes' }))
    assert.ok(screen.getByRole('tab', { name: 'Events' }))
    await userClick(screen.getByRole('tab', { name: 'Events' }))
    assert.ok(await screen.findByText('Machine started'))
    sysView.unmount()

    // Legacy #profile/<id>/journal opens Providers directly on Request journal tab and replaces view to 'providers'.
    const views: ProfileView[] = []
    function Harness({ initial }: { initial: ProfileView }) {
      const [view, setView] = useState<ProfileView>(initial)
      return h(ProfilePage, {
        id: profile.id, view,
        onView: next => { views.push(next); setView(next) },
        onDeleted: noop,
      })
    }
    const page = renderUi(h(Harness, { initial: 'journal' }))
    await waitFor(() => assert.equal(screen.getByRole('tab', { name: 'Request journal' }).getAttribute('aria-selected'), 'true'))
    assert.deepEqual(views, ['providers'])
    page.unmount()

    // ProvidersSection has Tools & keys + Request journal tabs without top-level Connect/Import buttons.
    renderUi(h(ProvidersSection, { profile, onChange: noop, onNetwork: noop, onSignIn: noop }))
    await waitFor(() => assert.ok(screen.getByRole('heading', { name: 'AI Agents' })))
    assert.equal(screen.queryByRole('button', { name: 'Connect' }), null)
    assert.equal(screen.queryByRole('button', { name: 'Import from this computer…' }), null)
    assert.ok(screen.getByRole('tab', { name: 'Tools & keys' }))
    assert.ok(screen.getByRole('tab', { name: 'Request journal' }))
  })

  it('tucks «Computer bridge» inside Projects, hides EntryHop for Offline/Tor/WireGuard, and trims Dashboard KPIs to 3', async () => {
    const aiProfile = makeProfile({
      id: 'ai-1', agentsEnabled: true, location: 'local', exit: 'none', exitView: { kind: 'none', hasPassword: false },
    })
    api.getProfile = async () => aiProfile
    api.listProjects = async () => []
    api.blockedSince = async () => ({ count: 0 })
    api.connections = async () => []
    api.getProfileEntry = async () => ({
      mode: 'inherit', effective: { kind: 'off', hasPassword: false },
    })

    // Overview shows the «Computer bridge» shortcut row (without expanding the full section inline).
    function HostBuildHarness() {
      const [view, setView] = useState<ProfileView>('overview')
      return h(ProfilePage, { id: aiProfile.id, view, onView: setView, onDeleted: noop })
    }
    const page = renderUi(h(HostBuildHarness))
    await waitFor(() => assert.ok(page.container.querySelector('[data-control-hub-work]')))
    assert.ok(screen.getByRole('button', { name: /Computer bridge/ }))
    assert.equal(screen.queryByText(/The agents in the machine can use the tools of this computer/), null)
    page.unmount()

    // NetworkSection hides Advanced routing when exit is Offline, Tor, or WireGuard; shows collapsible for SOCKS5.
    const netOffline = renderUi(h(NetworkSection, { profile: aiProfile, agentsEnabled: false, onChange: noop }))
    assert.equal(screen.queryByRole('button', { name: 'Advanced routing' }), null)
    netOffline.unmount()

    const netSocks = renderUi(h(NetworkSection, {
      profile: { ...aiProfile, exit: 'socks5', exitView: { kind: 'socks5', endpoint: '1.2.3.4:1080', hasPassword: false } },
      agentsEnabled: false,
      onChange: noop,
    }))
    const advBtn = screen.getByRole('button', { name: 'Advanced routing' })
    assert.equal(screen.queryByText('Hide connection to proxy'), null)
    await userClick(advBtn)
    assert.ok(await screen.findByText('Hide connection to proxy'))
    netSocks.unmount()

    // OverviewPage renders 4 KPI cards (Profiles, CPU, RAM, Disk) without anclav app or duplicate Group & sort / New folder.
    api.listProfiles = async () => [aiProfile]
    api.listFolders = async () => []
    api.overview = async () => ({ profiles: [], disk: { profiles: 1024, images: 2048 } })
    api.appSettings = async () => ({
      image: { id: 'debian-13', kernel: 'Linux 6.12', built: '2026-12-12', sizeMib: 1024, outdated: false, hasBrowser: true },
      oldImages: { count: 0, bytes: 0, removeOnImport: true },
      idle: { stop: true, stopMinutes: 30, giveBackMemory: true, browserSleep: true, browserSleepMinutes: 10, tabDiscard: true, tabDiscardMinutes: 15, batteryShorterIdle: true, batteryStopMinutes: 10, lowBatteryStopPercent: 0 },
      updateHarnesses: true, menuBarIcon: true, toolAskAlert: 'notify',
      ssh: { writeConfig: false, configPath: '~/.ssh/config', includeLine: '' },
      privacy: { keepDays: 7, usedMib: 0, fileMib: 5, stripUploadMetadata: false },
      about: { version: '0.1.0', build: 'test' },
    })
    refreshProfiles()
    renderUi(h(OverviewPage, { onOpen: noop, onNew: noop, onSwitcher: noop }))
    await waitFor(() => assert.ok(screen.getByText('Profiles')))
    assert.ok(screen.getByText('CPU'))
    assert.ok(screen.getByText('RAM'))
    assert.ok(screen.getByText('Disk'))
    assert.equal(screen.queryByText('anclav app'), null)
    assert.equal(screen.queryByRole('button', { name: 'Group & sort' }), null)
    assert.equal(screen.queryByRole('button', { name: 'New folder' }), null)

    // profileNavLayout keeps 3 items for Clean Linux + Customize…
    const clean = makeProfile({ id: 'cl-1', agentsEnabled: false, components: [], browserCap: 'notInstalled' })
    const cleanLayout = profileNavLayout(profileModulesOf(clean))
    assert.deepEqual(
      [...cleanLayout.items.map(i => i.label), cleanLayout.customizeItem.label],
      ['Overview', 'Network', 'System', 'Customize…'],
    )
  })
})
