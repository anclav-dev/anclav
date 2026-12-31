/* Overview & surface polish tests: top-pinned Overview with Running KPI + primary CTA,
   aligned OverviewMachineRow (no DayBars, max 2 tags + +N), 3-weight ProfileHeader,
   balanced 2x2 Panel ModuleCards without duplicate detail titles, true Spotlight
   ProfileSwitcher (borderless SearchInput, content-sized height, shortcut footer),
   flat SecretsSections rows, headerAction Providers buttons + 1-line Permissions,
   compact empty Vault row, non-hover ConnectionLog/Events rows, unified tab
   underlines & hairlines, BrowserWindow drag region, TrayWindow Quit icon + no
   negative margins, FileTree hidden '/' root, and consistent QuickStart buttons. */
import { strict as assert } from 'node:assert'
import { readFileSync } from 'node:fs'
import { afterEach, describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor, within } from './render.ts'
import { ProfileSwitcher } from '../src/app/ProfileSwitcher.tsx'
import { ProfileTopBar } from '../src/app/ProfileTopBar.tsx'
import { BrowserWindow } from '../src/features/browser/BrowserWindow.tsx'
import { FileTree } from '../src/features/files/FileTree.tsx'
import { ConnectionLogSection } from '../src/features/profile/ConnectionLog.tsx'
import { ConnectionsFullView } from '../src/features/profile/ConnectionsFullView.tsx'
import { EventsSection } from '../src/features/profile/EventsSection.tsx'
import { ModulesSection } from '../src/features/profile/ModulesSection.tsx'
import { ProfileHeader } from '../src/features/profile/ProfileHeader.tsx'
import { ProvidersSection } from '../src/features/profile/ProvidersSection.tsx'
import { VaultSection } from '../src/features/profile/VaultSection.tsx'
import { NewProfileTemplatesMenu, QuickStartBar } from '../src/features/profiles/NewProfileQuickStart.tsx'
import { MachinesSection } from '../src/features/profiles/OverviewMachines.tsx'
import { OverviewPage } from '../src/features/profiles/OverviewPage.tsx'
import { SecretsSettings } from '../src/features/settings/components/SecretsSections.tsx'
import { TrayWindow } from '../src/features/tray/TrayWindow.tsx'
import { api, type ProfileDetail, type ProfileSummary } from '../src/shared/api.ts'
import { refreshProfiles } from '../src/shared/profiles-store.ts'
import { Tabs, TabsList, TabsTab } from '../src/shared/ui/tabs.tsx'

const noop = () => {}

const saved = {
  listProfiles: api.listProfiles,
  listFolders: api.listFolders,
  overview: api.overview,
  usage: api.usage,
  appSettings: api.appSettings,
  secretStore: api.secretStore,
  harnesses: api.harnesses,
  harnessAccounts: api.harnessAccounts,
  discoverHostProviderConfigs: api.discoverHostProviderConfigs,
  listVaultEntries: api.listVaultEntries,
  listBrowserLogins: api.listBrowserLogins,
  listConnections: api.listConnections,
  onConnections: api.onConnections,
  machineEvents: api.machineEvents,
  cpuModels: api.cpuModels,
  deviceChoices: api.deviceChoices,
}

afterEach(() => {
  Object.assign(api, saved)
  refreshProfiles()
})

function makeProfile(overrides: Partial<ProfileDetail> = {}): ProfileDetail {
  return {
    id: 'overview-vm',
    name: 'Overview VM',
    state: 'running',
    exit: 'none',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    projects: 0,
    browserCap: 'ready',
    agentsEnabled: true,
    personaEnabled: true,
    vaultEnabled: true,
    device: {
      hostname: 'debian-overview',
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
    components: ['browser'],
    sshAlias: 'anclav-overview-vm',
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

describe('Overview, ProfileHeader, Modules 2x2 & Spotlight', () => {
  it('pins Overview to top, shows Running count + RAM KPI, primary New profile CTA, and decluttered rows', async () => {
    const runningProfile: ProfileSummary = {
      id: 'run-1', name: 'Work', state: 'running', exit: 'none',
      hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
      projects: 0, browserCap: 'ready', location: 'local',
      tags: ['rust', 'prod', 'gpu', 'extra'],
    }
    const stoppedProfile: ProfileSummary = {
      id: 'stop-1', name: 'Sandbox', state: 'stopped', exit: 'none',
      hardware: { cpu: 'Neoverse-N1', cores: 2, memoryMib: 2048 },
      projects: 0, browserCap: 'notInstalled', location: 'local',
    }
    api.listProfiles = async () => [runningProfile, stoppedProfile]
    api.listFolders = async () => []
    api.overview = async () => ({ profiles: [], disk: { profiles: 1024, images: 2048 } })
    api.usage = async () => ({
      app: { cpu: 1, memory: 64 * 1024 * 1024 },
      machines: { 'run-1': { cpu: 12, memory: 2 * 1024 * 1024 * 1024 } },
    })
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

    const { container } = renderUi(h(OverviewPage, { onOpen: noop, onNew: noop, onSwitcher: noop }))
    const root = container.firstElementChild as HTMLElement
    assert.ok(!root.className.includes('my-auto'), 'OverviewPage stays top-aligned so switching folder tabs never jumps vertically')
    assert.ok(!root.className.includes('pt-4'), 'OverviewPage must not add double top padding')

    await waitFor(() => assert.ok(screen.getByText('CPU')))
    const statStrip = container.querySelector('[data-slot="stat-strip"]') as HTMLElement
    assert.ok(statStrip.textContent?.includes('Profiles'))
    assert.ok(statStrip.textContent?.includes('CPU'))
    assert.ok(statStrip.textContent?.includes('RAM'))
    assert.ok(statStrip.textContent?.includes('Disk'))
    assert.ok(statStrip.textContent?.includes('1 running'))
    assert.ok(statStrip.querySelector('.stage-panel'), 'Stat cards use unified stage-panel surface')

    const newBtn = screen.getByRole('button', { name: 'New profile' })
    assert.ok(newBtn.className.includes('bg-primary'), '+ New profile uses primary accent variant')

    // OverviewMachineRow: no DayBars, max 2 inline tags + +2 overflow badge.
    const workRow = container.querySelector('[data-profile-id="run-1"]') as HTMLElement
    assert.ok(workRow)
    assert.equal(workRow.querySelector('figure[role="img"]'), null, 'DayBars removed from Overview rows')
    assert.ok(within(workRow).getByText('+2'), 'tags capped at 2 with +N overflow badge')
    assert.equal(within(workRow).queryByText('gpu') === null, true, '3rd tag collapsed into +N badge')
  })

  it('hosts primary CTA, workspace tools, and unified ⋯ menu in ProfileTopBar without duplicating them in ProfileHeader', () => {
    const devRunning = makeProfile({ state: 'running', agentsEnabled: true })
    const barView = renderUi(h(ProfileTopBar, {
      profileId: devRunning.id, profile: devRunning, onFiles: noop, onTerminal: noop,
      onBrowser: noop, onModules: noop, onDeleted: noop,
    }))
    const filesBtn = screen.getByRole('button', { name: 'Explorer' })
    const terminalBtn = screen.getByRole('button', { name: /Terminal/ })
    const browserBtn = screen.getByRole('button', { name: 'Browser' })
    const moreBtn = screen.getByRole('button', { name: 'More for Overview VM' })
    assert.ok(screen.getByRole('button', { name: 'Connect app' }).className.includes('bg-primary'))
    assert.equal(screen.queryByRole('button', { name: 'Choose editor' }), null)
    assert.ok(filesBtn.className.includes('border-transparent'))
    assert.ok(terminalBtn.className.includes('border-transparent'))
    assert.ok(browserBtn.className.includes('border-transparent'))
    assert.ok(moreBtn.className.includes('border-transparent'))
    barView.unmount()

    const headerView = renderUi(h(ProfileHeader, { profile: devRunning }))
    assert.equal(screen.queryByRole('button', { name: /Terminal/ }), null)
    assert.equal(screen.queryByRole('button', { name: 'Start' }), null)
    headerView.unmount()

    const stopped = makeProfile({ state: 'stopped', agentsEnabled: true })
    renderUi(h(ProfileTopBar, { profileId: stopped.id, profile: stopped, onTerminal: noop, onDeleted: noop }))
    assert.ok(screen.getByRole('button', { name: 'Start' }).className.includes('bg-primary'))
  })

  it('uses balanced 2x2 Panel grid in ModuleCards and removes duplicate titles under ModuleDetailHeader', async () => {
    api.listVaultEntries = async () => []
    api.listBrowserLogins = async () => ({ status: 'noBrowser', logins: [] })
    api.secretStore = async () => ({ chosen: { kind: 'keychain' }, stores: [{ kind: 'keychain', version: null, state: 'ready' }] })
    api.cpuModels = async () => []
    api.deviceChoices = async () => ({ zones: ['UTC'], locales: ['en_US.UTF-8'] })

    const profile = makeProfile({ components: [] })
    const cardsView = renderUi(h(ModulesSection, { profile, onChange: noop, onResources: noop }))
    const grid = cardsView.container.querySelector('.grid') as HTMLElement
    assert.ok(grid.className.includes('sm:grid-cols-2'))
    assert.ok(!grid.className.includes('lg:grid-cols-3'), 'no 3-column orphan layout')
    assert.equal(cardsView.container.querySelectorAll('[data-slot="panel"][role="article"]').length, 4)
    cardsView.unmount()

    const vaultDetail = renderUi(h(ModulesSection, { profile, module: 'vault', onChange: noop, onResources: noop }))
    await waitFor(() => assert.ok(screen.getByText('Vault is empty')))
    assert.ok(vaultDetail.container.querySelectorAll('h2').length <= 1, 'no duplicate Vault heading')
    vaultDetail.unmount()

    const deviceDetail = renderUi(h(ModulesSection, { profile, module: 'device', onChange: noop, onResources: noop }))
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'New device' })))
    assert.ok(deviceDetail.container.querySelectorAll('h2').length <= 1, 'no duplicate Device heading')
  })

  it('renders ProfileSwitcher as a compact Spotlight dialog without DialogHeader or fixed height', async () => {
    api.listProfiles = async () => [{
      id: 'alpha', name: 'Alpha', state: 'stopped', exit: 'none',
      hardware: { cpu: 'Neoverse-N1', cores: 2, memoryMib: 2048 },
      projects: 0, browserCap: 'notInstalled', location: 'local',
    }]
    api.listFolders = async () => []
    refreshProfiles()

    renderUi(h(ProfileSwitcher, { open: true, onOpenChange: noop, onPick: noop }))
    const dialog = await screen.findByRole('dialog')
    assert.equal(dialog.getAttribute('data-fixed-height'), null, 'content-sized height, not fixedHeight')
    assert.equal(dialog.querySelector('[data-slot="dialog-header"]'), null, 'no DialogHeader')
    assert.equal(within(dialog).queryByRole('button', { name: 'Close' }), null, 'no close X button')
    const searchGroup = dialog.querySelector('[data-slot="search-input"]') as HTMLElement
    assert.ok(searchGroup.className.includes('h-11') && searchGroup.className.includes('border-b'))
    const footer = dialog.querySelector('[data-slot="switcher-footer"]') as HTMLElement
    assert.ok(footer.textContent?.includes('↑↓') && footer.textContent?.includes('↵') && footer.textContent?.includes('Esc'))
  })
})

describe('Surface polish checklist', () => {
  it('renders flat radio rows in SecretsSettings with no nested ChoiceCards', async () => {
    api.secretStore = async () => ({
      chosen: { kind: 'keychain' },
      stores: [
        { kind: 'keychain', version: null, state: 'ready' },
        { kind: '1password', version: '2.30.0', state: 'ready' },
        { kind: 'bitwarden', version: null, state: 'noProgram' },
      ],
    })
    const { container } = renderUi(h(SecretsSettings))
    const radios = await screen.findAllByRole('radio')
    assert.equal(radios.length, 3)
    assert.equal(container.querySelector('[data-slot="choice-card"]'), null, 'no matryoshka ChoiceCards')
    assert.ok(container.querySelector('[role="radiogroup"]')?.className.includes('divide-y'))
  })

  it('omits clunky Local config / Import buttons on HarnessCard when no host configs exist and keeps Permissions to 1 line', async () => {
    api.harnesses = async () => ({
      harnesses: [{
        id: 'claude-code', title: 'Claude Code', installed: '1.0.0', latest: '1.0.0',
        providers: [], signsIn: false, permissionMode: 'ask',
      }],
      providers: [], endpoints: [], claudeCode: null, variables: [],
    })
    api.harnessAccounts = async () => ({ stopped: false, accounts: [], unreadable: [] })
    api.discoverHostProviderConfigs = async () => []
    const profile = makeProfile()
    const { container } = renderUi(h(ProvidersSection, { profile, onChange: noop, onNetwork: noop, onSignIn: noop }))
    const claudeRow = await screen.findByRole('button', { name: /Claude Code/ })
    assert.equal(screen.queryByRole('button', { name: 'Connect' }), null)
    assert.equal(screen.queryByRole('button', { name: 'Import from this computer…' }), null)
    await userClick(claudeRow)
    assert.ok(screen.getByText('Permissions'))
    assert.equal(screen.queryByText('Local config'), null)
    assert.equal(screen.queryByRole('button', { name: 'Import from this computer…' }), null)
    assert.equal(container.textContent?.includes('Explicit CLI flags override'), false, 'duplicate permissions line removed')
    assert.equal(container.querySelector('.gap-10'), null, 'ProvidersSection uses unified gap-6, not gap-10')
  })

  it('shows a compact empty Vault row without duplicate Add entry button', async () => {
    api.listVaultEntries = async () => []
    api.listBrowserLogins = async () => ({ status: 'noBrowser', logins: [] })
    api.secretStore = async () => ({ chosen: { kind: 'keychain' }, stores: [{ kind: 'keychain', version: null, state: 'ready' }] })

    const { container } = renderUi(h(VaultSection, { profile: makeProfile({ components: [] }) }))
    await waitFor(() => assert.ok(screen.getByText('Vault is empty')))
    assert.equal(container.querySelector('[data-slot="empty"]'), null, 'no tall Empty block')
    assert.equal(screen.getAllByRole('button', { name: 'Add entry' }).length, 1, 'only header Add entry button')
  })

  it('removes hover tint on non-clickable ConnectionLog/Events rows and hides Recent activity row', async () => {
    api.listConnections = async () => [{ at: 1_765_000_000, host: 'example.com', port: 443, bytes: 512, verdict: 'allowed' }]
    api.onConnections = () => noop
    api.machineEvents = async () => [{ at: 1_765_000_000, kind: 'started', facts: { by: 'you' } }]

    const conn = renderUi(h(ConnectionLogSection, { profileId: 'overview-vm', onOpenAll: noop }))
    const hostEl = await screen.findByText('example.com:443')
    assert.equal(screen.queryByRole('button', { name: /Recent activity/ }), null)
    assert.ok(!hostEl.parentElement!.className.includes('hover:bg-accent'))
    conn.unmount()

    const fullConn = renderUi(h(ConnectionsFullView, { profileId: 'overview-vm', onBack: noop }))
    const fullHost = await screen.findByText('example.com:443')
    assert.ok(!fullHost.closest('.px-3')!.className.includes('hover:bg-accent'), 'ConnectionsFullView rows have no hover tint')
    fullConn.unmount()

    renderUi(h(EventsSection, { profileId: 'overview-vm' }))
    const startedEl = await screen.findByText('Machine started')
    assert.ok(!startedEl.closest('.px-4')!.className.includes('hover:bg-accent'))
  })

  it('grants BrowserWindow drag/maximize ACL permissions and prevents OverviewMachineRow column overflow', async () => {
    const cap = JSON.parse(readFileSync(new URL('../../apps/desktop/capabilities/browser.json', import.meta.url), 'utf8')) as { permissions: string[] }
    assert.ok(cap.permissions.includes('core:window:allow-start-dragging'))
    assert.ok(cap.permissions.includes('core:window:allow-internal-toggle-maximize'))

    const runningWithMany: ProfileSummary = {
      id: 'm1', name: 'Very Long Profile Name', state: 'running', exit: 'socks5',
      hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
      projects: 0, browserCap: 'ready', location: 'local', tags: ['alpha', 'beta', 'gamma'],
    }
    const { container } = renderUi(h(MachinesSection, {
      profiles: [runningWithMany], folders: [],
      overview: {
        profiles: [{
          id: 'm1',
          harnesses: [
            { id: 'claude-code', title: 'Claude Code' }, { id: 'codex', title: 'Codex' },
            { id: 'opencode', title: 'OpenCode' }, { id: 'aider', title: 'Aider' }, { id: 'gemini', title: 'Gemini' },
          ],
          days: [], updates: 0,
        }],
        disk: { profiles: 0, images: 0 },
      },
      addresses: { m1: { country: 'GB', ip: '2001:0db8:85a3:0000:0000:8a2e:0370:7334' } },
      now: Date.now() / 1000, sort: 'name', onOpen: noop, onNew: noop,
    }))
    const row = container.querySelector('[data-profile-id="m1"]') as HTMLElement
    const identity = row.querySelector('[data-slot="machine-identity"]') as HTMLElement
    const exitCell = row.querySelector('[data-slot="machine-exit"]') as HTMLElement
    const agentsCell = row.querySelector('[data-slot="machine-agents"]') as HTMLElement
    assert.ok(identity.className.includes('overflow-hidden'))
    assert.ok(within(identity).getByText('Very Long Profile Name').className.includes('min-w-16'))
    assert.ok(exitCell.className.includes('min-w-0') && exitCell.className.includes('overflow-hidden'))
    assert.ok(agentsCell.className.includes('overflow-hidden'))
    assert.equal(agentsCell.querySelectorAll('svg').length, 2, 'caps >3 harnesses to 2 icons + +N badge')
    assert.ok(within(agentsCell).getByText('+3'))
  })

  it('adds BrowserWindow drag region, TrayWindow Quit icon without negative margins, hides FileTree / root, aligns tabs & QuickStart', async () => {
    const bw = renderUi(h(BrowserWindow))
    assert.ok(bw.container.querySelector('[data-tauri-drag-region]'), 'BrowserWindow toolbar is draggable')
    bw.unmount()

    api.listProfiles = async () => [{
      id: 't1', name: 'TrayVM', state: 'stopped', exit: 'none',
      hardware: { cpu: 'Neoverse-N1', cores: 2, memoryMib: 2048 },
      projects: 0, browserCap: 'notInstalled', location: 'local',
    }]
    api.usage = async () => ({ app: { cpu: 1, memory: 64 }, machines: {} })
    refreshProfiles()
    const tray = renderUi(h(TrayWindow))
    const quitBtn = await screen.findByRole('button', { name: 'Quit' })
    assert.ok(quitBtn.querySelector('svg'), 'Quit button renders LogOutIcon')
    assert.equal(tray.container.querySelector('.-mx-2'), null, 'no negative margins in TrayWindow rows')
    tray.unmount()

    const treeStub = { read: new Map([['/', { status: 'ready' as const, entries: [] }]]), open: new Set<string>(), load: noop, unfold: noop, foldAll: noop, reload: noop }
    const ftRoot = renderUi(h(FileTree, {
      homePath: '/home/sam', root: '/', tree: treeStub, showHidden: false, picked: null,
      onPick: noop, onOpen: noop, actions: { download: noop, upload: noop, rename: noop, make: noop, remove: noop },
      onUpload: noop, onShowHidden: noop,
    }))
    assert.equal(ftRoot.container.querySelector('p[title="/"]'), null, 'lonely / root path hidden')
    ftRoot.unmount()

    const tabView = renderUi(h(Tabs, { value: 'a', onValueChange: noop, look: 'header' },
      h(TabsList, { 'aria-label': 'Folders' }, h(TabsTab, { value: 'a' }, 'All')),
    ))
    const tabEl = within(tabView.container).getByRole('tab', { name: 'All' })
    assert.ok(tabEl.className.includes('-mb-px') && tabEl.className.includes('data-active:border-foreground'))
    tabView.unmount()

    const qs = renderUi(h('div', null,
      h(NewProfileTemplatesMenu, {
        activeTemplateId: null, templates: [], profiles: [], copyingProfile: false,
        onSelectTemplate: noop, onDeleteTemplate: noop, onCopyProfile: noop, onStartSaveTemplate: noop,
      }),
      h(QuickStartBar, {
        imageState: 'ready', activePreset: 'ai-agent', savingOpen: true,
        onSelectPreset: noop, onSaveTemplate: async () => null, onCancelSave: noop,
      }),
    ))
    assert.ok(screen.getByRole('button', { name: 'Templates' }).className.includes('border-input'))
    assert.ok(screen.getByRole('button', { name: 'Save' }).className.includes('h-7'))
    assert.ok(screen.getByRole('button', { name: 'Cancel' }).className.includes('h-7'))
    qs.unmount()
  })

  it('unifies OverviewFolders tab strip with -mb-px over MachinesSection header border', () => {
    const { container } = renderUi(h(MachinesSection, {
      profiles: [], folders: [], overview: null, addresses: {},
      now: Date.now() / 1000, sort: 'name', onOpen: noop, onNew: noop,
    }))
    const tablist = screen.getByRole('tablist', { name: 'Folders' })
    assert.ok(tablist.closest('.-mb-px'), 'FolderTabsBar aligns cleanly over card header border')
    assert.ok(container.querySelector('[data-slot="panel"]'))
  })
})
