/* Stage 1 (Control Hub + Carbon Shell) tests:
   - Matte Carbon palette tokens (`#0b0b0b`, `#111111`, `#121212`, WCAG AA orange)
   - Persistent profile sidebar (no ProfileNav replacement, PanelLeft + quiet `+`
     in 40 px header, no duplicate `+` in ProfilesSection, Search ⌘K + Settings
     at bottom and in folded rail, monochrome folders by default)
   - Unified 40 px ProfileTopBar (live status dot, name, exit/flag, live RAM,
     Start vs Open in <Editor> ▾ vs Browser CTA for Private Browser, Stop never
     orange, Files / Browser / Terminal ⌃~, unified `⋯` menu)
   - Slimmed ProfileHeader (alerts/metadata only, zero duplicate toolbar) and
     preset-adapted ControlHubModules navigation. */
import { strict as assert } from 'node:assert'
import { readFileSync } from 'node:fs'
import { afterEach, describe, it } from 'node:test'
import { useState } from 'react'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor, within } from './render.ts'
import { AppSidebar } from '../src/app/AppSidebar.tsx'
import { ProfileTopBar } from '../src/app/ProfileTopBar.tsx'
import { ConnectDialogHost } from '../src/app/ProfileTopBarEditor.tsx'
import { OVERVIEW, SETTINGS } from '../src/app/tabs.ts'
import { useAppKeys } from '../src/app/useAppKeys.ts'
import { dropProfile, workspaceNow } from '../src/app/workspace-mode-store.ts'
import { ConnectEditorDialog } from '../src/features/profile/ConnectEditorDialog.tsx'
import { ControlHubModules } from '../src/features/profile/ControlHubModules.tsx'
import { ProfileHeader } from '../src/features/profile/ProfileHeader.tsx'
import { ProfilesSection } from '../src/features/profiles/index.ts'
import { RAIL_MEDIA } from '../src/features/sidebar-rail/index.ts'
import { api, type ExternalAppView, type ProfileDetail, type ProfileSummary } from '../src/shared/api.ts'
import {
  contrastRatio, DEFAULT_ACCENT, DEFAULT_BACKGROUND, DEFAULT_FIELD, DEFAULT_SURFACE,
} from '../src/shared/color-math.ts'
import { resetExternalAppsCacheForTests, useExternalAppsCatalog } from '../src/shared/external-apps-store.ts'
import { DEFAULT_FOLDER_COLOR, folderIconColorClass, refreshFolders } from '../src/shared/folders-store.ts'
import { isMacPlatform } from '../src/shared/lib/keybindings.ts'
import { useKeybindings } from '../src/shared/lib/use-keybindings.ts'
import { refreshProfiles } from '../src/shared/profiles-store.ts'
import { STORAGE_KEYS, readStored, removeStored } from '../src/shared/storage.ts'

const noop = () => {}

const saved = {
  listProfiles: api.listProfiles,
  listFolders: api.listFolders,
  listExternalApps: api.listExternalApps,
  connectExternalApp: api.connectExternalApp,
  listProjects: api.listProjects,
  exitAddress: api.exitAddress,
  usage: api.usage,
  getProfile: api.getProfile,
  onPorts: api.onPorts,
  restartMachine: api.restartMachine,
  setKeybindings: api.setKeybindings,
  matchMedia: window.matchMedia,
}

afterEach(() => {
  Object.assign(api, {
    listProfiles: saved.listProfiles,
    listFolders: saved.listFolders,
    listExternalApps: saved.listExternalApps,
    connectExternalApp: saved.connectExternalApp,
    listProjects: saved.listProjects,
    exitAddress: saved.exitAddress,
    usage: saved.usage,
    getProfile: saved.getProfile,
    onPorts: saved.onPorts,
    restartMachine: saved.restartMachine,
    setKeybindings: saved.setKeybindings,
  })
  window.matchMedia = saved.matchMedia
  removeStored(STORAGE_KEYS.lastExternalEditor)
  resetExternalAppsCacheForTests()
  dropProfile('kbd-vm')
  refreshProfiles()
  refreshFolders()
})

function makeProfile(overrides: Partial<ProfileDetail> = {}): ProfileDetail {
  return {
    id: 'hub1-vm',
    name: 'Carbon Box',
    state: 'running',
    exit: 'socks5',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    projects: 0,
    browserCap: 'ready',
    agentsEnabled: true,
    personaEnabled: false,
    vaultEnabled: false,
    device: {
      hostname: 'debian-hub1',
      user: 'dev',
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
    exitView: { kind: 'socks5', endpoint: '1.2.3.4:1080', hasPassword: false },
    exitPin: { mode: 'off' },
    components: ['browser'],
    sshAlias: 'anclav-hub1-vm',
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

describe('Hub Stage 1: Carbon palette tokens', () => {
  it('sets matte Carbon dark tokens and WCAG AA brand orange in theme.css and color-math.ts', () => {
    const theme = readFileSync(new URL('../src/styles/theme.css', import.meta.url), 'utf8')
    assert.match(theme, /--background:\s*#141414;/)
    assert.match(theme, /--app-chrome-background:\s*#141414;/)
    assert.match(theme, /--sidebar:\s*#080808;/)
    assert.match(theme, /--card:\s*#080808;/)
    assert.match(theme, /--popover:\s*#171717;/)
    assert.match(theme, /--popup:\s*#1b1b1b;/)
    assert.match(theme, /--field:\s*#1e1e1e;/)
    assert.match(theme, /--accent:\s*#262626;/)
    assert.match(theme, /--border:\s*#262626;/)
    assert.match(theme, /--brand-accent:\s*oklch\(0\.57 0\.175 45\);/)
    assert.match(theme, /--brand-accent-foreground:\s*#ffffff;/)

    assert.equal(DEFAULT_BACKGROUND, '#141414')
    assert.equal(DEFAULT_SURFACE, '#080808')
    assert.equal(DEFAULT_FIELD, '#1e1e1e')
    assert.equal(DEFAULT_ACCENT, '#c64a00')
    assert.ok(contrastRatio(DEFAULT_ACCENT, '#ffffff') >= 4.5, 'brand orange meets WCAG AA with white text')
    assert.ok(contrastRatio(DEFAULT_FIELD, '#8c8c8c') >= 4.5, 'placeholder meets WCAG AA on Carbon field')
  })
})

describe('Hub Stage 1: Persistent profile sidebar & monochrome folders', () => {
  it('keeps profile list visible with active selection, PanelLeft + `+` header, Search ⌘K + Settings footer, and monochrome default folders', async () => {
    const appSrc = readFileSync(new URL('../src/app/App.tsx', import.meta.url), 'utf8')
    assert.doesNotMatch(appSrc, /ProfileNav/, 'ProfileNav replacement removed from App.tsx')
    assert.match(appSrc, /selectedId=\{profile\}/, 'active profile stays highlighted in persistent sidebar')

    const profiles: ProfileSummary[] = [
      makeProfile({ id: 'p-1', name: 'Alpha', folder: 'f-mono' }),
      makeProfile({ id: 'p-2', name: 'Beta', folder: 'f-custom' }),
    ]
    api.listProfiles = async () => profiles
    api.listFolders = async () => [
      { id: 'f-mono', name: 'Default Folder', color: DEFAULT_FOLDER_COLOR },
      { id: 'f-custom', name: 'Accent Folder', color: 3 },
    ]
    refreshProfiles()
    refreshFolders()

    let newClicks = 0
    let searchClicks = 0
    let toggleClicks = 0
    const { container } = renderUi(h(AppSidebar, {
      tab: 'overview',
      selectedTab: null,
      mainTabs: [OVERVIEW],
      bottomTabs: [SETTINGS],
      onPick: noop,
      onStep: noop,
      onHome: noop,
      onNewProfile: () => { newClicks += 1 },
      onSwitcher: () => { searchClicks += 1 },
      onToggleCollapsed: () => { toggleClicks += 1 },
      list: h(ProfilesSection, { selectedId: 'p-1', onSelect: noop }),
    }))

    // 44 px traffic-light header: PanelLeft + anclav wordmark on left, quiet `+` on right.
    const titlebar = container.querySelector('[data-desktop-titlebar]') as HTMLElement
    assert.ok(titlebar && titlebar.hasAttribute('data-tauri-drag-region'))
    const headerButtons = within(titlebar).getAllByRole('button')
    assert.equal(headerButtons.length, 3)
    assert.equal(headerButtons[0].getAttribute('aria-label'), 'Hide the sidebar')
    assert.equal(headerButtons[1].getAttribute('aria-label'), 'anclav — overview')
    assert.equal(headerButtons[2].getAttribute('aria-label'), 'New profile')
    assert.equal(screen.getAllByRole('button', { name: 'New profile' }).length, 1, 'only one + button in sidebar')
    await userClick(headerButtons[0])
    await userClick(headerButtons[2])
    assert.equal(toggleClicks, 1)
    assert.equal(newClicks, 1)

    // Profile list remains visible with Alpha selected.
    await waitFor(() => assert.ok(screen.getByRole('button', { name: /Alpha/ })))
    assert.equal(screen.getByRole('button', { name: /Alpha/ }).getAttribute('aria-current'), 'page')
    assert.ok(screen.getByRole('button', { name: /Beta/ }))

    // Monochrome folder icon by default; custom colour only when explicitly assigned.
    assert.equal(folderIconColorClass(DEFAULT_FOLDER_COLOR), 'text-sidebar-muted-foreground')
    assert.equal(folderIconColorClass(3), 'text-tag-3-foreground')
    const monoRow = container.querySelector('[data-folder-id="f-mono"]') as HTMLElement
    const customRow = container.querySelector('[data-folder-id="f-custom"]') as HTMLElement
    assert.ok(monoRow.querySelector('.text-sidebar-muted-foreground'), 'default folder is monochrome')
    assert.ok(customRow.querySelector('.text-tag-3-foreground'), 'custom-coloured folder keeps its tint')

    // Search ⌘K sits directly above Settings at the bottom of the sidebar.
    const searchBtn = screen.getByRole('button', { name: /Search/ })
    assert.ok(searchBtn.textContent?.includes('⌘K') || searchBtn.textContent?.includes('Ctrl+K'))
    await userClick(searchBtn)
    assert.equal(searchClicks, 1)
    assert.ok(screen.getByRole('button', { name: 'Settings' }))
  })

  it('includes Search ⌘K in folded SidebarRail mode', async () => {
    window.matchMedia = ((query: string) => ({
      matches: query === RAIL_MEDIA,
      media: query,
      addEventListener: noop,
      removeEventListener: noop,
    })) as never

    let searchClicks = 0
    renderUi(h(AppSidebar, {
      tab: 'settings',
      selectedTab: 'settings',
      mainTabs: [OVERVIEW],
      bottomTabs: [SETTINGS],
      onPick: noop,
      onStep: noop,
      onHome: noop,
      onSwitcher: () => { searchClicks += 1 },
      list: h('div', null, 'profiles'),
    }))

    const railSearch = screen.getByRole('button', { name: /Search/ })
    await userClick(railSearch)
    assert.equal(searchClicks, 1)
  })
})

describe('Hub Stage 1: Unified 40 px ProfileTopBar, slim ProfileHeader & ControlHubModules', () => {
  it('shows live status, exit country, RAM, Files/Browser/Terminal, Open in <Editor> ▾ CTA, and unified ⋯ menu with non-orange Stop', async () => {
    const devProfile = makeProfile({ id: 'dev-1', name: 'Dev Box', state: 'running', exit: 'socks5', agentsEnabled: true })
    const editors: ExternalAppView[] = [
      { id: 'cursor', title: 'Cursor', kind: 'editor', installed: true, directRemote: true },
      { id: 'vscode', title: 'VS Code', kind: 'editor', installed: true, directRemote: true },
    ]
    const launched: Array<[string, string]> = []
    api.listExternalApps = async () => editors
    api.connectExternalApp = async (profileId, appId) => {
      launched.push([profileId, appId])
      return { sshAlias: 'anclav-dev-1', guestPath: '/home/dev', sshEnabled: true, launched: true, directRemote: true }
    }
    api.exitAddress = async () => ({ ip: '198.51.100.7', country: 'NL' })
    api.usage = async () => ({
      app: { memory: 64_000_000 },
      total: { memory: Math.round(1.5 * 1024 ** 3) },
      machines: { 'dev-1': { memory: Math.round(1.4 * 1024 ** 3), cpu: 5 } },
    })
    api.getProfile = async () => devProfile
    api.onPorts = () => noop

    let filesToggled = 0
    let terminalClicks = 0
    let modulesClicks = 0
    const { container } = renderUi(h(ProfileTopBar, {
      profileId: devProfile.id,
      profile: devProfile,
      rescue: true,
      onFiles: () => { filesToggled += 1 },
      onTerminal: () => { terminalClicks += 1 },
      onModules: () => { modulesClicks += 1 },
      onDeleted: noop,
    }))

    const bar = container.querySelector('[data-profile-topbar]') as HTMLElement
    assert.ok(bar && bar.hasAttribute('data-tauri-drag-region') && bar.hasAttribute('data-rescue-inset'))
    assert.ok(within(bar).getByText('Dev Box'))
    await waitFor(() => assert.ok(bar.querySelector('[data-profile-exit]')?.textContent === 'NL'))
    await waitFor(() => assert.ok(bar.querySelector('[data-profile-ram]')?.textContent?.includes('1.4 GB')))

    // Primary orange CTA is single «Connect app» button (no chevron dropdown, opens dialog directly).
    const primaryBtn = screen.getByRole('button', { name: 'Connect app' })
    assert.ok(primaryBtn.hasAttribute('data-editor-cta'))
    assert.ok(primaryBtn.className.includes('bg-primary'), 'Connect app uses brand orange primary CTA')
    assert.equal(screen.queryByRole('button', { name: 'Choose editor' }), null)
    api.getProfile = async () => devProfile
    api.listProjects = async () => []
    await userClick(primaryBtn)
    assert.ok(await screen.findByText('Connect external app'))
    assert.deepEqual(launched, [], 'clicking Connect app must open dialog without launching directly')
    await userClick(await screen.findByRole('button', { name: /^Cursor/ }))
    await waitFor(() => assert.deepEqual(launched, [['dev-1', 'cursor']]))
    assert.equal(readStored(STORAGE_KEYS.lastExternalEditor), 'cursor')
    await userClick(screen.getAllByRole('button', { name: 'Close' })[0]!)

    // Workspace buttons: Explorer, Terminal ⌃~, Browser.
    await userClick(screen.getByRole('button', { name: 'Explorer' }))
    await userClick(screen.getByRole('button', { name: /Terminal/ }))
    assert.equal(filesToggled, 1)
    assert.equal(terminalClicks, 1)
    assert.ok(screen.getByRole('button', { name: 'Browser' }))

    // Single unified ⋯ menu holds Restart, non-orange destructive Stop, Copy ssh, Manage modules…, Delete….
    await userClick(screen.getByRole('button', { name: 'More for Dev Box' }))
    assert.ok(await screen.findByRole('menuitem', { name: 'Restart' }))
    const stopItem = screen.getByRole('menuitem', { name: 'Stop' })
    assert.equal(stopItem.getAttribute('data-variant'), 'destructive', 'Stop uses destructive variant, never orange')
    assert.equal(stopItem.className.includes('bg-primary'), false)
    assert.ok(screen.getByRole('menuitem', { name: 'Copy the ssh command' }))
    assert.ok(screen.getByRole('menuitem', { name: 'Rename' }))
    assert.ok(screen.getByRole('menuitem', { name: 'Icon & color…' }))
    assert.ok(screen.getByRole('menuitem', { name: 'Pin' }))
    assert.ok(screen.getByRole('menuitem', { name: 'Export…' }))
    assert.ok(screen.getByRole('menuitem', { name: 'Delete (stop it first)' }))
    await userClick(screen.getByRole('menuitem', { name: 'Manage modules…' }))
    assert.equal(modulesClicks, 1)
  })

  it('uses Start primary CTA when stopped, Browser primary CTA for Private Browser (hiding Terminal into ⋯), and keeps ProfileHeader alert-only', async () => {
    const stopped = makeProfile({ id: 'stop-1', name: 'Stopped Box', state: 'stopped', exit: 'none' })
    const stoppedView = renderUi(h(ProfileTopBar, { profileId: stopped.id, profile: stopped }))
    const startBtn = screen.getByRole('button', { name: 'Start' })
    assert.ok(startBtn.className.includes('bg-primary'))
    assert.equal(stoppedView.container.querySelector('[data-profile-exit]')?.textContent, 'Offline')
    assert.equal(stoppedView.container.querySelector('[data-profile-ram]'), null)
    stoppedView.unmount()

    const priv = makeProfile({
      id: 'pb-hub1', name: 'Private Surf', state: 'running', exit: 'tor',
      agentsEnabled: false, components: ['browser'], browserCap: 'ready', personaEnabled: true, vaultEnabled: true,
    })
    const privView = renderUi(h(ProfileTopBar, { profileId: priv.id, profile: priv, onTerminal: noop }))
    const browserCta = screen.getByRole('button', { name: 'Browser' })
    assert.ok(browserCta.className.includes('bg-primary'), 'Private Browser promotes Browser to primary CTA')
    assert.equal(screen.queryByRole('button', { name: /Terminal/ }), null, 'Terminal hidden from Private Browser top bar')
    await userClick(screen.getByRole('button', { name: 'More for Private Surf' }))
    assert.ok(await screen.findByRole('menuitem', { name: 'Terminal' }))
    assert.ok(screen.getByRole('menuitem', { name: 'Stop' }))
    privView.unmount()

    // Slimmed ProfileHeader renders alerts/subtitle with zero duplicate action toolbar.
    const headerView = renderUi(h(ProfileHeader, { profile: { ...priv, stale: true } }))
    assert.ok(screen.getByRole('button', { name: 'Restart now' }))
    assert.equal(screen.queryByRole('button', { name: 'Start' }), null)
    assert.equal(screen.queryByRole('button', { name: 'Browser' }), null)
    assert.equal(screen.queryByRole('button', { name: /More for/ }), null)
    headerView.unmount()

    // ControlHubModules adapts cleanly to Clean Linux (zero inactive clutter, quiet hint only).
    const clean = makeProfile({ id: 'clean-1', agentsEnabled: false, components: [], browserCap: 'notInstalled' })
    const modView = renderUi(h(ControlHubModules, { profile: clean, running: false, onOpen: noop }))
    assert.equal(within(modView.container).queryByRole('button', { name: /Ports/ }), null)
    assert.equal(within(modView.container).queryByRole('button', { name: /AI Agents/ }), null)
    assert.equal(within(modView.container).queryByRole('button', { name: /^Browser/ }), null)
    assert.ok(modView.container.textContent?.includes('Optional modules'))
  })
})

describe('Hub Stage 1: Review regression guards', () => {
  it('keys ProfileTopBar by profile in App.tsx, protects 720-1020px overflow, and hides SidebarToggle in narrow drawer', () => {
    const appSrc = readFileSync(new URL('../src/app/App.tsx', import.meta.url), 'utf8')
    assert.match(appSrc, /<ProfileTopBar[\s\S]*key=\{profile\}/, 'App.tsx keys ProfileTopBar by active profile id')

    const profile = makeProfile({ id: 'resp-1', name: 'Very Long Profile Name For Compact Windows', state: 'running' })
    const barView = renderUi(h(ProfileTopBar, {
      profileId: profile.id, profile, onFiles: noop, onTerminal: noop,
    }))
    const bar = barView.container.querySelector('[data-profile-topbar]') as HTMLElement
    assert.ok(bar.className.includes('@container/topbar') && bar.className.includes('overflow-hidden'))
    const nameEl = bar.querySelector('[data-profile-name]') as HTMLElement
    const exitEl = bar.querySelector('[data-profile-exit]') as HTMLElement
    assert.ok(nameEl.className.includes('min-w-16'))
    assert.equal(exitEl.classList.contains('shrink-0'), false, 'exit label shrinks before crushing profile name')
    assert.ok(exitEl.className.includes('@max-[680px]/topbar:hidden'))
    const filesBtn = screen.getByRole('button', { name: 'Explorer' })
    assert.equal(filesBtn.getAttribute('aria-label'), 'Explorer')
    assert.ok(filesBtn.querySelector('span')?.className.includes('@max-[960px]/topbar:hidden'))
    barView.unmount()

    const sb = renderUi(h(AppSidebar, {
      tab: 'overview', selectedTab: 'overview', mainTabs: [OVERVIEW], bottomTabs: [SETTINGS],
      list: h('div', null, 'profiles'), onPick: noop, onStep: noop, onHome: noop,
      onNewProfile: noop, onToggleCollapsed: noop,
    }))
    const toggleBtn = screen.getByRole('button', { name: 'Hide the sidebar' })
    assert.ok(toggleBtn.closest('.narrow\\:hidden'), 'desktop SidebarToggle hidden inside narrow mobile drawer')
    const titlebar = sb.container.querySelector('[data-desktop-titlebar]') as HTMLElement
    assert.ok(within(titlebar).getByRole('button', { name: 'anclav — overview' }), 'wordmark rendered in sidebar titlebar')
    assert.ok(within(titlebar).getByRole('button', { name: 'New profile' }))
    sb.unmount()
  })

  it('does not refetch api.getProfile in ConnectDialogHost across parent re-renders', async () => {
    const detail = makeProfile({ id: 'poll-1', name: 'Poll Box' })
    let fetches = 0
    api.getProfile = async () => { fetches += 1; return detail }
    api.listProjects = async () => []
    api.listExternalApps = async () => []

    function Parent() {
      const [tick, setTick] = useState(0)
      return h('div', null,
        h('button', { type: 'button', 'data-tick': '', onClick: () => setTick(n => n + 1) }, 'Tick'),
        h(ConnectDialogHost, { profileId: detail.id, open: true, onClose: () => { void tick } }),
      )
    }

    const { container } = renderUi(h(Parent))
    await waitFor(() => assert.equal(fetches, 1))
    // Simulate parent re-renders (e.g. 1s RAM poll ticks) creating fresh inline onClose callbacks.
    const tickBtn = container.querySelector('[data-tick]') as HTMLElement
    await userClick(tickBtn)
    await userClick(tickBtn)
    assert.equal(fetches, 1, 'ConnectDialogHost must not refetch getProfile when only onClose identity changes')
  })

  it('retries listExternalApps after transient failure and remembers directRemote editor launched from ConnectEditorDialog', async () => {
    let calls = 0
    const editors: ExternalAppView[] = [
      { id: 'zed', title: 'Zed', kind: 'editor', installed: true, directRemote: true },
    ]
    const flakyList = async () => {
      calls += 1
      if (calls === 1) throw new Error('transient IPC error')
      return editors
    }
    api.listExternalApps = flakyList
    api.listProjects = async () => []
    api.connectExternalApp = async () => ({
      sshAlias: 'anclav-retry-1', guestPath: '/home/dev', sshEnabled: true, launched: true, directRemote: true,
    })

    const CatalogProbe = () => {
      const { apps } = useExternalAppsCatalog()
      return h('span', { 'data-probe': '' }, apps.map(a => a.title).join(',') || 'empty')
    }
    const first = renderUi(h(CatalogProbe))
    await waitFor(() => assert.equal(calls, 1))
    assert.equal(screen.getByText('empty').textContent, 'empty')
    first.unmount()

    // Next mount retries cleanly instead of staying permanently stuck on cached [].
    const second = renderUi(h(CatalogProbe))
    assert.ok(await screen.findByText('Zed'))
    assert.equal(calls, 2)
    second.unmount()

    // Launching a directRemote editor from ConnectEditorDialog updates lastExternalEditor.
    const prof = makeProfile({ id: 'retry-1', state: 'running' })
    const dlg = renderUi(h(ConnectEditorDialog, { profile: prof, open: true, onClose: noop }))
    await userClick(await screen.findByRole('button', { name: /^Zed/ }))
    await waitFor(() => assert.equal(readStored(STORAGE_KEYS.lastExternalEditor), 'zed'))
    dlg.unmount()
  })

  it('shares useMachine restarting state between ProfileHeader and ProfileTopBar', async () => {
    const prof = makeProfile({ id: 'sync-1', name: 'Sync Box', state: 'running', stale: true })
    let resolveRestart: (() => void) | null = null
    api.restartMachine = () => new Promise<void>(resolve => { resolveRestart = resolve })

    renderUi(h('div', null,
      h(ProfileTopBar, { profileId: prof.id, profile: prof }),
      h(ProfileHeader, { profile: prof }),
    ))

    await userClick(screen.getByRole('button', { name: 'Restart now' }))
    assert.ok(await screen.findByRole('button', { name: /Restarting/ }), 'ProfileTopBar reflects Restarting immediately')
    await act(async () => { resolveRestart?.() })
    await waitFor(() => assert.equal(screen.queryByRole('button', { name: /Restarting/ }), null))
  })

  it('lets user-rebound ctrl+` win over the Ctrl+Backquote terminal fallback in useAppKeys', async () => {
    api.setKeybindings = async () => {}
    let switcherOpens = 0
    const bound = isMacPlatform() ? 'ctrl+`' : 'mod+`'
    function KeyHarness() {
      const { save } = useKeybindings()
      useAppKeys({
        profile: 'kbd-vm',
        onToggleSidebar: noop,
        onSettings: noop,
        onProfile: noop,
        onNewProfile: noop,
        onSwitcher: () => { switcherOpens += 1 },
      })
      return h('div', null,
        h('button', { type: 'button', onClick: () => save({ 'switcher.open': bound }) }, 'Bind'),
        h('button', { type: 'button', onClick: () => save({}) }, 'Reset'),
      )
    }

    renderUi(h(KeyHarness))
    await userClick(screen.getByRole('button', { name: 'Bind' }))
    await act(async () => {
      fireEvent.keyDown(window, { code: 'Backquote', key: '`', ctrlKey: true, metaKey: false, altKey: false })
    })
    assert.equal(switcherOpens, 1, 'user-rebound ctrl+` fires switcher.open')
    assert.equal(workspaceNow('kbd-vm').terminal.open, false, 'fallback terminal does not hijack user-rebound ctrl+`')
    await userClick(screen.getByRole('button', { name: 'Reset' }))
  })
})
