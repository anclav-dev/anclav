/* Stage 2 + Unified Profile Settings tests:
   - Control Hub strictly 2 top status blocks (`Network`, `System`, `sm:grid-cols-2`)
     with zero Ports duplication and zero `api.onPorts` subscription
   - Active alerts only (zero visual noise when healthy/idle)
   - Quick Editors (1-click launch + rememberLastEditor + SSH copy + All apps…) & Projects discipline
   - Connected Modules 1-line hairline list + Manage modules + Clean Linux zero-clutter hint
   - Unified Profile Settings (`ProfileSettingsView` + `ProfileSettingsNav`):
     - `ProfileDrawer.tsx` removed completely
     - 1-click sidebar switching between Network, System, Ports, Host build, active modules, Manage modules
     - `← <Profile name>` returns cleanly to Control Hub
     - Escape closes only when visible, not in `[hidden]`, and no nested popup is open
     - Spotlight jumps highlight cleanly inside `ProfileSettingsView`
     - ProfileView deep-links (`ports`, `host-build`, `projects`, legacy redirects)
   - OverviewPage top-aligned stability & non-overlapping overlay-top-right ShortcutHint. */
import { strict as assert } from 'node:assert'
import { existsSync, readFileSync } from 'node:fs'
import { afterEach, describe, it } from 'node:test'
import { useEffect, useState } from 'react'

import { act, h, renderUi, screen, userClick, waitFor, within } from './render.ts'
import { addressFromHash, profileHash } from '../src/app/tabs.ts'
import { ControlHubModules } from '../src/features/profile/ControlHubModules.tsx'
import { ControlHubStatusGrid } from '../src/features/profile/ControlHubStatusGrid.tsx'
import { ControlHubWorkSection } from '../src/features/profile/ControlHubWorkSection.tsx'
import { ProfileHeader } from '../src/features/profile/ProfileHeader.tsx'
import { ProfilePage } from '../src/features/profile/ProfilePage.tsx'
import { ProfileSettingsView } from '../src/features/profile/ProfileSettingsView.tsx'
import { isProfileView, isWideProfileSettingsView, type ProfileView } from '../src/features/profile/profile-view.ts'
import { SettingsSection } from '../src/shared/ui/settings/settings-layout.tsx'
import { OverviewPage } from '../src/features/profiles/OverviewPage.tsx'
import { api, type ProfileDetail } from '../src/shared/api.ts'
import { resetExternalAppsCacheForTests } from '../src/shared/external-apps-store.ts'
import { clearSpotlight, requestSpotlight } from '../src/shared/lib/spotlight.ts'
import { refreshProfiles } from '../src/shared/profiles-store.ts'
import { STORAGE_KEYS, removeStored } from '../src/shared/storage.ts'

const noop = () => {}

const saved = {
  getProfile: api.getProfile, listProfiles: api.listProfiles, listFolders: api.listFolders,
  overview: api.overview, appSettings: api.appSettings, listProjects: api.listProjects,
  listExternalApps: api.listExternalApps, connectExternalApp: api.connectExternalApp,
  exitAddress: api.exitAddress, usage: api.usage, diskUsage: api.diskUsage,
  harnesses: api.harnesses, harnessAccounts: api.harnessAccounts, listVaultEntries: api.listVaultEntries,
  listBrowserLogins: api.listBrowserLogins, browserSettings: api.browserSettings,
  secretStore: api.secretStore, cpuModels: api.cpuModels, deviceChoices: api.deviceChoices,
  connections: api.connections, listProxies: api.listProxies, onPorts: api.onPorts, onHarnesses: api.onHarnesses,
  listSnapshots: api.listSnapshots, blockedSince: api.blockedSince, getProfileEntry: api.getProfileEntry,
  hostBuildStatus: api.hostBuildStatus,
}

afterEach(() => {
  Object.assign(api, saved)
  clearSpotlight()
  resetExternalAppsCacheForTests()
  removeStored(STORAGE_KEYS.lastExternalEditor)
})

function makeProfile(overrides: Partial<ProfileDetail> = {}): ProfileDetail {
  return {
    id: 'hub2-dev', name: 'Dev Box', state: 'stopped', exit: 'none',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 }, projects: 0,
    browserCap: 'ready', agentsEnabled: true, personaEnabled: false, vaultEnabled: false,
    components: ['browser'],
    device: {
      hostname: 'debian-hub2', user: 'dev', cpu: 'neoverse-n1', timezone: 'UTC',
      locale: 'en_US.UTF-8', mac: '52:54:00:11:22:33',
      machineId: '11223344556677889900aabbccddeeff', diskSerial: 'hub2disk01',
    },
    resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
    sizes: {
      maxCores: 8, minMemoryMib: 512, maxMemoryMib: 16384, comfortableMemoryMib: 12288,
      minDiskMib: 8192, comfortableDiskMib: 262144, maxDiskMib: 524288,
    },
    exitView: { kind: 'none', hasPassword: false }, exitPin: { mode: 'off' },
    sshAlias: 'anclav-hub2-dev', sshConfigEnabled: true, location: 'local', encrypted: false,
    hostBuildEnabled: false, hostBuildMode: 'off', stale: false, exitChanged: false, outdated: false,
    privacy: { presets: [], blocked: [] }, ports: [],
    ...overrides,
  }
}

describe('Hub Stage 2: Control Hub strictly 2 status blocks, alerts, work section & modules', () => {
  it('always renders strictly 2 wide status blocks (Network and System) with zero Ports block or onPorts polling', async () => {
    let portSubscriptions = 0
    api.exitAddress = async () => ({ ip: '198.51.100.42', country: 'DE' })
    api.usage = async () => ({
      app: { memory: 64_000_000 },
      total: { memory: 1_500_000_000 },
      machines: { 'hub2-dev': { memory: 1_200_000_000, cpu: 4.5 } },
    })
    api.diskUsage = async () => 2_500_000_000
    api.onPorts = () => { portSubscriptions += 1; return noop }

    const opened: ProfileView[] = []
    let networkClicks = 0
    const aiRunning = makeProfile({
      state: 'running',
      exit: 'socks5',
      exitView: { kind: 'socks5', endpoint: '198.51.100.42:1080', hasPassword: false },
      projects: 1,
      encrypted: true,
      check: { ok: true, checks: 20, at: 1_765_000_000, findings: [] },
      ports: [{ guestPort: 5173, hostPort: 5173, listening: true, pinned: false }],
    })

    const aiView = renderUi(h(ControlHubStatusGrid, {
      profile: aiRunning,
      running: true,
      onOpen: v => opened.push(v),
      onOpenNetwork: () => { networkClicks += 1 },
    }))

    assert.equal(aiView.container.querySelectorAll('[data-status-block]').length, 2, 'strictly 2 top status blocks')
    assert.equal(aiView.container.querySelector('[data-status-block="ports"]'), null, 'no Ports block in ControlHubStatusGrid')
    assert.equal(aiView.container.querySelector('[data-status-block="sync"]'), null, 'no redundant Sync block')
    assert.equal(portSubscriptions, 0, 'ControlHubStatusGrid never subscribes to api.onPorts')
    assert.ok(aiView.container.querySelector('[data-control-hub-status]')?.className.includes('sm:grid-cols-2'))

    const netBlock = aiView.container.querySelector('[data-status-block="network"]') as HTMLElement
    await waitFor(() => assert.ok(netBlock.textContent?.includes('🇩🇪')))
    assert.ok(netBlock.textContent?.includes('198.51.100.42'))
    assert.ok(netBlock.textContent?.includes('0 leaks'))
    assert.ok(aiView.container.querySelector('[data-status-block="system"]')?.textContent?.includes('Encrypted'))

    await userClick(netBlock)
    await userClick(aiView.container.querySelector('[data-status-block="system"]') as HTMLElement)
    assert.equal(networkClicks, 1)
    assert.deepEqual(opened, ['system'])
    aiView.unmount()

    // Stopped remote profile also renders strictly 2 blocks (with server name inside System) and must NOT poll api.usage().
    let usageCalls = 0
    api.usage = async () => { usageCalls += 1; return { app: { memory: 1 }, total: { memory: 1 }, machines: {} } }
    opened.length = 0
    const remoteStopped = makeProfile({
      id: 'remote-1', location: 'server', serverName: 'eu-west-1', state: 'stopped',
    })
    const remoteView = renderUi(h(ControlHubStatusGrid, {
      profile: remoteStopped, running: false, onOpen: v => opened.push(v), onOpenNetwork: noop,
    }))
    assert.equal(usageCalls, 0, 'stopped ControlHubStatusGrid must not subscribe to api.usage()')
    assert.equal(remoteView.container.querySelectorAll('[data-status-block]').length, 2)
    assert.equal(remoteView.container.querySelector('[data-status-block="ports"]'), null)
    const sysBlock = remoteView.container.querySelector('[data-status-block="system"]') as HTMLElement
    assert.ok(sysBlock.textContent?.includes('eu-west-1'))
    await userClick(sysBlock)
    assert.deepEqual(opened, ['system'])
    remoteView.unmount()
  })

  it('renders zero noise in alertsOnly ProfileHeader when healthy and shows alerts when stale', () => {
    const healthy = makeProfile({ state: 'stopped', stale: false, outdated: false })
    const cleanView = renderUi(h(ProfileHeader, { profile: healthy, alertsOnly: true }))
    assert.equal(cleanView.container.innerHTML, '', 'healthy alertsOnly header renders zero DOM noise')
    cleanView.unmount()

    const stale = makeProfile({ state: 'running', stale: true })
    renderUi(h(ProfileHeader, { profile: stale, alertsOnly: true }))
    assert.ok(screen.getByRole('button', { name: 'Restart now' }))
  })

  it('shows Projects for AI Agent & Clean Linux without redundant Quick editors, and hides for empty Private Browser', async () => {
    api.listProjects = async () => []

    const aiView = renderUi(h(ControlHubWorkSection, {
      profile: makeProfile(), running: true, onChange: noop,
    }))
    assert.ok(await screen.findByRole('button', { name: 'Add project' }))
    assert.equal(screen.queryByText('Quick editors'), null, 'Quick editors removed from ControlHub')
    assert.equal(aiView.container.querySelector('[data-quick-editors]'), null)
    aiView.unmount()

    const pbEmpty = makeProfile({ agentsEnabled: false, components: ['browser'], browserCap: 'ready', projects: 0 })
    const pbEmptyView = renderUi(h(ControlHubWorkSection, { profile: pbEmpty, running: false, onChange: noop }))
    assert.equal(pbEmptyView.container.innerHTML, '')
    pbEmptyView.unmount()

    const pbWithProject = makeProfile({ agentsEnabled: false, components: ['browser'], browserCap: 'ready', projects: 1 })
    const pbFullView = renderUi(h(ControlHubWorkSection, { profile: pbWithProject, running: false, onChange: noop }))
    assert.ok(await within(pbFullView.container).findByRole('button', { name: 'Add project' }))
    assert.equal(within(pbFullView.container).queryByText('Quick editors'), null)
    pbFullView.unmount()
  })

  it('renders Connected Modules 1-line hairline list and Clean Linux quiet hint', async () => {
    api.harnesses = async () => ({
      harnesses: [
        { id: 'claude-code', title: 'Claude Code', installed: '1.0.0', latest: '1.0.0', update: false, login: 'claude' },
      ],
      providers: [], endpoints: [], claudeCode: null, variables: [],
    })
    api.onHarnesses = () => noop
    api.listVaultEntries = async () => [
      { id: 'v1', label: 'Bank', username: 'u', hasTotp: true, updatedAt: 1 },
    ]
    api.onPorts = () => noop

    const opened: ProfileView[] = []
    const fullProfile = makeProfile({
      agentsEnabled: true,
      components: ['browser'],
      browserCap: 'ready',
      vaultEnabled: true,
      personaEnabled: true,
      ports: [{ guestPort: 5173, hostPort: 5173, listening: true, pinned: false }],
    })
    const fullView = renderUi(h(ControlHubModules, { profile: fullProfile, running: true, onOpen: v => opened.push(v) }))
    await waitFor(() => assert.ok(fullView.container.textContent?.includes('Claude Code')))
    await waitFor(() => assert.ok(fullView.container.textContent?.includes('1 2FA')))
    assert.equal(within(fullView.container).queryByRole('button', { name: /Ports/ }), null, 'Ports removed from Connected modules')
    await userClick(within(fullView.container).getByRole('button', { name: /Manage modules/ }))
    await userClick(within(fullView.container).getByRole('button', { name: /Vault/ }))
    assert.deepEqual(opened, ['modules', 'vault'])
    fullView.unmount()

    const cleanProfile = makeProfile({ agentsEnabled: false, components: [], browserCap: 'noLayer', vaultEnabled: false, personaEnabled: false })
    const cleanView = renderUi(h(ControlHubModules, { profile: cleanProfile, running: false, onOpen: noop }))
    assert.equal(within(cleanView.container).queryByRole('button', { name: /Ports/ }), null)
    assert.equal(within(cleanView.container).queryByRole('button', { name: /AI Agents/ }), null)
    assert.equal(within(cleanView.container).queryByRole('button', { name: /Isolated Browser/ }), null)
    assert.ok(cleanView.container.textContent?.includes('Optional modules'))
  })
})

describe('Unified Profile Settings: Slide-Over Drawer -> Full Screen top tabs, Escape guard & deep-links', () => {
  it('removes ProfileDrawer & vertical ProfileSettingsNav, toggles Expand <-> Dock without unmounting children, switches full-screen top tabs, and guards Escape', async () => {
    assert.equal(existsSync(new URL('../src/features/profile/ProfileDrawer.tsx', import.meta.url)), false)
    assert.equal(existsSync(new URL('../src/features/profile/ProfileSettingsNav.tsx', import.meta.url)), false)
    assert.equal(existsSync(new URL('../src/features/profile/ProfileSectionTabs.tsx', import.meta.url)), false)
    assert.equal(isWideProfileSettingsView('providers'), true)
    assert.equal(isWideProfileSettingsView('browser'), true)
    assert.equal(isWideProfileSettingsView('modules'), true)
    assert.equal(isWideProfileSettingsView('network'), true)
    assert.equal(isWideProfileSettingsView('system'), false)
    assert.equal(isWideProfileSettingsView('ports'), false)
    assert.equal(isWideProfileSettingsView('host-build'), false)

    const tokensCss = readFileSync(new URL('../src/styles/design-tokens.css', import.meta.url), 'utf8')
    assert.equal(tokensCss.includes('[data-profile-settings]'), false, 'no [data-profile-settings] CSS hack')
    assert.equal(tokensCss.includes('[data-profile-drawer]'), false, 'no stale [data-profile-drawer] selector')
    assert.equal(tokensCss.includes('[data-control-hub] [data-slot="settings-group"]'), false, 'SettingsGroup is natively flat Carbon everywhere')

    // Unified flat Carbon SettingsSection + SettingsGroup contract (muted uppercase kicker, no heading icon, boxless divide-y).
    const flatSec = renderUi(h(SettingsSection, {
      title: 'Session',
      icon: h('svg', { 'data-test-heading-icon': '' }),
    }, h('div', null, 'Row 1')))
    const heading = flatSec.container.querySelector('h2') as HTMLElement
    assert.ok(heading.className.includes('uppercase') && heading.className.includes('text-2xs') && heading.className.includes('text-muted-foreground'))
    assert.equal(heading.querySelector('[data-test-heading-icon]'), null, 'SettingsSection omits icons from group headings')
    const group = flatSec.container.querySelector('[data-slot="settings-group"]') as HTMLElement
    assert.ok(group.className.includes('rounded-2xl') && group.className.includes('stage-panel'))
    assert.ok(group.className.includes('stage-panel-divided'))
    assert.equal(group.className.includes('bg-card'), false, 'no bg-card fill on grouped SettingsGroup')
    assert.equal(group.className.includes('bg-muted'), false, 'no bg-muted fill on grouped SettingsGroup')
    flatSec.unmount()

    let closes = 0
    let mounts = 0
    const picked: ProfileView[] = []
    const profile = makeProfile({
      id: 'unified-1',
      name: 'Dev Box',
      location: 'local',
      agentsEnabled: true,
      components: ['browser'],
      browserCap: 'ready',
      vaultEnabled: true,
      personaEnabled: true,
    })

    function StickyChild() {
      useEffect(() => { mounts += 1 }, [])
      return h('div', null, 'Network body')
    }

    const { container } = renderUi(h(ProfileSettingsView, {
      profile,
      view: 'network',
      onSelect: v => picked.push(v),
      onClose: () => { closes += 1 },
      children: h(StickyChild),
    }))

    assert.equal(mounts, 1)
    assert.equal(container.querySelector('[data-profile-settings]')?.getAttribute('data-settings-mode'), 'drawer')
    assert.ok(container.querySelector('[data-profile-settings-backdrop]'))
    assert.equal(container.querySelector('[data-profile-settings-tabs]'), null, 'compact header only in peek drawer mode')

    // Docked drawer section switcher lets user jump to any applicable section without leaving the drawer.
    const switcher = container.querySelector('[data-profile-settings-switcher]') as HTMLElement
    assert.ok(switcher, 'docked drawer renders compact section switcher dropdown trigger')
    await userClick(switcher)
    const activeItem = await waitFor(() => {
      const el = document.querySelector('[data-profile-settings-menu-item="network"]') as HTMLElement | null
      assert.ok(el)
      return el
    })
    assert.equal(activeItem.hasAttribute('data-active'), true)
    assert.ok(activeItem.querySelector('svg'), 'active item renders check indicator')
    assert.ok(document.querySelector('[data-profile-settings-menu-item="modules"]')?.textContent?.includes('Manage modules'))
    await userClick(document.querySelector('[data-profile-settings-menu-item="vault"]') as HTMLElement)
    assert.equal(picked.at(-1), 'vault')
    assert.equal(container.querySelector('[data-profile-settings]')?.getAttribute('data-settings-mode'), 'drawer')

    // Expand -> full screen with compact horizontal top tab strip; child NEVER remounts.
    await userClick(screen.getByRole('button', { name: 'Expand' }))
    assert.equal(container.querySelector('[data-profile-settings]')?.getAttribute('data-settings-mode'), 'full')
    assert.equal(container.querySelector('[data-profile-settings-backdrop]'), null)
    assert.equal(mounts, 1, 'toggling Expand must never unmount children')

    const tabs = container.querySelector('[data-profile-settings-tabs]') as HTMLElement
    assert.ok(tabs)
    assert.equal(tabs.querySelector('[data-profile-settings-tab="network"]')?.getAttribute('aria-current'), 'page')

    // 1-click navigation across all applicable Profile & active Module tabs + Modules.
    for (const [id, label] of [
      ['system', 'System'],
      ['ports', 'Ports'],
      ['host-build', 'Host build'],
      ['providers', 'AI Agents'],
      ['browser', 'Browser'],
      ['vault', 'Vault'],
      ['device', 'Device Identity'],
      ['modules', 'Modules'],
    ] as const) {
      await userClick(within(tabs).getByRole('button', { name: label }))
      assert.equal(picked.at(-1), id)
    }

    // Back to hub button returns to Control Hub.
    await userClick(screen.getByRole('button', { name: 'Back to hub' }))
    assert.equal(closes, 1)

    // Dock as drawer shrinks back to ~544 px Slide-Over Drawer without unmounting children.
    await userClick(screen.getByRole('button', { name: 'Dock as drawer' }))
    assert.equal(container.querySelector('[data-profile-settings]')?.getAttribute('data-settings-mode'), 'drawer')
    assert.ok(container.querySelector('[data-profile-settings-backdrop]'))
    assert.equal(mounts, 1, 'toggling Dock as drawer must never unmount children')

    // Escape does NOT close while a nested dialog or combobox popup is open.
    for (const slot of ['dialog-popup', 'combobox-popup']) {
      const popup = document.body.appendChild(document.createElement('div'))
      popup.setAttribute('data-slot', slot)
      await act(async () => { window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })) })
      assert.equal(closes, 1, `Escape ignored while ${slot} is open`)
      popup.remove()
    }

    // Escape does NOT close while sitting inside a `[hidden]` ancestor.
    container.setAttribute('hidden', '')
    await act(async () => { window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })) })
    assert.equal(closes, 1, 'Escape ignored while inside [hidden] container')
    container.removeAttribute('hidden')

    // Escape and backdrop click both close Profile Settings once visible and free of nested popups.
    await act(async () => { window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })) })
    assert.equal(closes, 2)
    await userClick(container.querySelector('[data-profile-settings-backdrop]') as HTMLElement)
    assert.equal(closes, 3)
  })

  it('opens uniformly as Peek Drawer from Control Hub, expands to top-tab Full Screen, preserves Spotlight, resets fromModules on tab switch, and redirects invalid host-build', async () => {
    assert.equal(isProfileView('ports'), true)
    assert.equal(isProfileView('host-build'), true)
    assert.equal(isProfileView('projects'), true)
    assert.equal(addressFromHash(profileHash('p1', 'ports'), false).view, 'ports')
    assert.equal(addressFromHash(profileHash('p1', 'host-build'), false).view, 'host-build')
    assert.equal(addressFromHash(profileHash('p1', 'projects'), false).view, 'projects')

    const profile = makeProfile({
      id: 'p-unified',
      name: 'Unified Box',
      vaultEnabled: true,
      personaEnabled: false,
      components: ['browser'],
      browserCap: 'ready',
    })
    api.getProfile = async () => profile
    api.listProjects = async () => []
    api.listExternalApps = async () => []
    api.listVaultEntries = async () => []
    api.listBrowserLogins = async () => ({ status: 'noBrowser', logins: [] })
    api.secretStore = async () => ({ chosen: { kind: 'keychain' }, stores: [{ kind: 'keychain', version: null, state: 'ready' }] })
    api.harnesses = async () => ({ harnesses: [], providers: [], endpoints: [], claudeCode: null, variables: [] })
    api.onHarnesses = () => noop
    api.onPorts = () => noop
    api.listSnapshots = async () => []
    api.blockedSince = async () => ({ count: 0 })
    api.connections = async () => []
    api.getProfileEntry = async () => ({ mode: 'inherit', effective: { kind: 'off', hasPassword: false } })
    api.listProxies = async () => []

    function Harness() {
      const [view, setView] = useState<ProfileView>('overview')
      return h(ProfilePage, { id: profile.id, view, onView: setView, onDeleted: noop })
    }

    const page = renderUi(h(Harness))
    await waitFor(() => assert.ok(page.container.querySelector('[data-control-hub-status]')))
    assert.equal(page.container.querySelector('[data-profile-settings]'), null)

    // Clicking Manage modules from Control Hub ALSO opens uniformly as Peek Drawer (no random full screen).
    await userClick(within(page.container).getByRole('button', { name: /Manage modules/ }))
    const modDrawer = await waitFor(() => {
      const el = page.container.querySelector('[data-profile-settings]') as HTMLElement | null
      assert.ok(el)
      return el
    })
    assert.equal(modDrawer.getAttribute('data-settings-mode'), 'drawer', 'Manage modules opens in uniform Peek Drawer from Control Hub')
    assert.ok(page.container.querySelector('[data-control-hub]')?.hasAttribute('inert'), 'covered ControlHub is inert')
    await userClick(within(modDrawer).getByRole('button', { name: 'Close' }))
    await waitFor(() => assert.equal(page.container.querySelector('[data-profile-settings]'), null))

    // Clicking Vault row opens Peek Drawer directly WITHOUT redundant ModuleDetailHeader («← Modules»).
    await userClick(within(page.container).getByRole('button', { name: /Vault/ }))
    const settings = await waitFor(() => {
      const el = page.container.querySelector('[data-profile-settings]') as HTMLElement | null
      assert.ok(el)
      return el
    })
    assert.equal(settings.getAttribute('data-settings-mode'), 'drawer')
    assert.equal(within(settings).queryByRole('button', { name: 'Modules' }), null, 'redundant ModuleDetailHeader hidden in direct drawer')

    // Expand to Full Screen -> compact horizontal top tab strip switches to Host build & Modules cleanly.
    await userClick(within(settings).getByRole('button', { name: 'Expand' }))
    assert.equal(settings.getAttribute('data-settings-mode'), 'full')
    const tabBar = settings.querySelector('[data-profile-settings-tabs]') as HTMLElement
    assert.equal(within(tabBar).queryByRole('button', { name: 'Device Identity' }), null, 'inactive module omitted from top tabs')

    await userClick(within(tabBar).getByRole('button', { name: 'Host build' }))
    assert.ok(await within(settings).findByText('Run builds on this computer'))

    // Spotlight jump inside Profile Settings highlights Network exit when switching back to Network.
    requestSpotlight('profile:exit')
    await userClick(within(tabBar).getByRole('button', { name: 'Network' }))
    await waitFor(() => {
      const spot = settings.querySelector('[data-spotlight-target="profile:exit"]')
      assert.equal(spot?.getAttribute('data-spotlight'), 'active')
    })

    // Back to hub closes Full-Screen Settings and returns cleanly to Control Hub.
    await userClick(within(settings).getByRole('button', { name: 'Back to hub' }))
    await waitFor(() => assert.equal(page.container.querySelector('[data-profile-settings]'), null))
    assert.ok(page.container.querySelector('[data-control-hub]'))
    page.unmount()

    // Drilling in from Modules catalog preserves ← Modules back path & switch, even for disabled AI Agents.
    const disabledAgents = makeProfile({ id: 'p-agents-off', agentsEnabled: false, components: [], browserCap: 'notInstalled' })
    api.getProfile = async () => disabledAgents
    function ModHarness() {
      const [view, setView] = useState<ProfileView>('modules')
      return h(ProfilePage, { id: disabledAgents.id, view, onView: setView, onDeleted: noop })
    }
    const modPage = renderUi(h(ModHarness))
    const agentsCard = await waitFor(() => within(modPage.container).getByRole('article', { name: 'AI Agents' }))
    await userClick(within(agentsCard).getByRole('button', { name: 'Configure' }))
    assert.ok(await within(modPage.container).findByText('AI Agents are off'))
    await userClick(within(modPage.container).getByRole('button', { name: 'Modules' }))
    assert.ok(await within(modPage.container).findByRole('article', { name: 'Isolated Browser' }))
    modPage.unmount()

    // Switching to a module via Full-Screen top tab strip clears `fromModules` (no stale «← Modules» header),
    // whether coming from Modules or after drilling into a module card.
    const multiMod = makeProfile({
      id: 'p-multi-mod',
      agentsEnabled: true,
      components: ['browser'],
      browserCap: 'ready',
      vaultEnabled: true,
      personaEnabled: true,
    })
    api.getProfile = async () => multiMod
    api.browserSettings = async () => ({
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
    }) as unknown as Awaited<ReturnType<typeof api.browserSettings>>
    api.deviceChoices = async () => ({ zones: ['UTC'], locales: ['en_US.UTF-8'] })
    function TabSwitchHarness() {
      const [view, setView] = useState<ProfileView>('modules')
      const [expanded, setExpanded] = useState(true)
      return h(ProfilePage, {
        id: multiMod.id,
        view,
        settingsExpanded: expanded,
        onSettingsExpandedChange: setExpanded,
        onView: setView,
        onDeleted: noop,
      })
    }
    const tabPage = renderUi(h(TabSwitchHarness))
    const tabsEl = await waitFor(() => {
      const el = tabPage.container.querySelector('[data-profile-settings-tabs]') as HTMLElement | null
      assert.ok(el)
      return el
    })
    const bodyEl = tabPage.container.querySelector('[data-profile-settings-body]') as HTMLElement
    // 1. Clicking Vault directly in Full-Screen top tabs from Modules hides ModuleDetailHeader.
    await userClick(within(tabsEl).getByRole('button', { name: 'Vault' }))
    await waitFor(() => assert.equal(tabPage.container.querySelector('[data-profile-settings]')?.getAttribute('data-profile-settings-section'), 'vault'))
    assert.equal(within(bodyEl).queryByRole('button', { name: 'Modules' }), null, 'direct top-tab pick from Modules hides ← Modules header')
    // 2. Drilling into Vault via Modules card shows ← Modules, then clicking Browser in top tabs clears it.
    await userClick(within(tabsEl).getByRole('button', { name: 'Modules' }))
    const vaultCard = await waitFor(() => within(bodyEl).getByRole('article', { name: 'Vault' }))
    await userClick(within(vaultCard).getByRole('button', { name: 'Configure' }))
    assert.ok(await within(bodyEl).findByRole('button', { name: 'Modules' }), 'card drill-down shows ← Modules header')
    await userClick(within(tabsEl).getByRole('button', { name: 'Browser' }))
    await waitFor(() => assert.equal(tabPage.container.querySelector('[data-profile-settings]')?.getAttribute('data-profile-settings-section'), 'browser'))
    assert.equal(within(bodyEl).queryByRole('button', { name: 'Modules' }), null, 'top-tab switch after drill-down clears ← Modules header')
    tabPage.unmount()

    // Deep-linking `#profile/<id>/host-build` on a local Private Browser (0 projects, host build off) redirects to overview.
    const pbNoHostBuild = makeProfile({
      id: 'p-pb-no-hb',
      location: 'local',
      agentsEnabled: false,
      components: ['browser'],
      browserCap: 'ready',
      projects: 0,
      hostBuildEnabled: false,
      hostBuildMode: 'off',
    })
    api.getProfile = async () => pbNoHostBuild
    const redirects: Array<{ view: ProfileView; replace?: boolean }> = []
    const hbRedirectPage = renderUi(h(ProfilePage, {
      id: pbNoHostBuild.id,
      view: 'host-build',
      onView: (next, opts) => redirects.push({ view: next, replace: opts?.replace }),
      onDeleted: noop,
    }))
    await waitFor(() => assert.deepEqual(redirects, [{ view: 'overview', replace: true }]))
    hbRedirectPage.unmount()

    // OverviewPage stays top-aligned (no my-auto vertical jump on folder switch) & keeps non-overlapping overlay-top-right ShortcutHint.
    api.listProfiles = async () => [profile]
    api.listFolders = async () => []
    api.overview = async () => ({ profiles: [], disk: { profiles: 0, images: 0 } })
    api.appSettings = async () => ({
      image: { id: 'debian-13', kernel: 'Linux 6.12', built: '2026-12-12', sizeMib: 1024, outdated: false, hasBrowser: true },
      oldImages: { count: 0, bytes: 0, removeOnImport: true },
      idle: { stop: true, stopMinutes: 30, giveBackMemory: true, browserSleep: true, browserSleepMinutes: 10, tabDiscard: true, tabDiscardMinutes: 15, batteryShorterIdle: true, batteryStopMinutes: 10, lowBatteryStopPercent: 0 },
      updateHarnesses: true, menuBarIcon: true,
      ssh: { writeConfig: false, configPath: '~/.ssh/config', includeLine: '' },
      privacy: { keepDays: 7, usedMib: 0, fileMib: 5, stripUploadMetadata: false },
      about: { version: '0.1.0', build: 'test' },
    })
    refreshProfiles()
    const ov = renderUi(h(OverviewPage, { onOpen: noop, onNew: noop, onSwitcher: noop }))
    await waitFor(() => assert.ok(within(ov.container).getByRole('button', { name: 'Go to a profile' })))
    const switcherBtn = within(ov.container).getByRole('button', { name: 'Go to a profile' })
    const hint = switcherBtn.querySelector('[data-slot="shortcut-hint"]')
    assert.equal(hint?.getAttribute('data-placement'), 'overlay-top-right')
    const pageViewSrc = readFileSync(new URL('../src/app/PageView.tsx', import.meta.url), 'utf8')
    assert.match(pageViewSrc, /min-h-full/, 'PageView keeps min-h-full for full-height page column')
  })
})
