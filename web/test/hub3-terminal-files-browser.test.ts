/* Stage 3 (Control Hub + Unified Profile Settings + Carbon) tests:
   - Bottom `TerminalDrawer`: toggle via `ProfileTopBar` & `⌃~`, multi-tab create/switch/close
     with `CloseGuard`, 1-click 50/50 Split + Unsplit preserving tabs, 100% Maximize + Restore,
     height clamping & persistence in `STORAGE_KEYS.terminalHeight`, Hide preserving shells,
     `onShowTerminalTab` auto-open, and Escape isolation from `ProfileSettingsView`.
   - `FilesWorkspace`: toggle via `ProfileTopBar` (`aria-pressed`), 2-column tree + multi-tab
     `FilePane`, `revealFile` / `focusFiles`, clicking profile name returns to Control Hub.
   - `BrowserWorkspace`: 100% width with `BrowserVaultPopover` (clickable TOTP chip + fixed
     desktop `micro` buttons), auto-enter for running `Private Browser`, 1-click toggle back
     to Control Hub without killing browser, `showInProfileBrowser(id, url)` navigation.
   - All 15 external app brand SVG icons (`ExternalAppIcon` + `ProfileTopBarEditor`) and
     `OverviewPage` Running KPI showing both RAM and CPU %. */
import { strict as assert } from 'node:assert'
import { readFileSync } from 'node:fs'
import { after, afterEach, before, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { useState } from 'react'
import { BrowserWorkspace } from '../src/app/BrowserWorkspace.tsx'
import { CloseGuard } from '../src/app/CloseGuard.tsx'
import { FilesWorkspace } from '../src/app/FilesWorkspace.tsx'
import { ProfileTopBar } from '../src/app/ProfileTopBar.tsx'
import { TerminalDrawer } from '../src/app/TerminalDrawer.tsx'
import { useBrowserPages } from '../src/app/browser-pages.ts'
import { useAppKeys } from '../src/app/useAppKeys.ts'
import {
  DEFAULT_TERMINAL_HEIGHT, MIN_TERMINAL_HEIGHT, autoEnterBrowser, clampTerminalHeight,
  EMPTY_WORKSPACE, openBrowser, openFile, setSurface, showHub, toggleBrowser, toggleFiles,
  toggleMaximizeTerminal,
} from '../src/app/workspace-mode-model.ts'
import {
  closeTerminalTab, dropProfile, followProfiles, resetTerminalHeight, setTerminalHeight,
  useWorkspace, workspaceNow, workspaces,
} from '../src/app/workspace-mode-store.ts'
import { ExternalAppIcon } from '../src/features/profile/ConnectHandoffBox.tsx'
import { ProfileSettingsView } from '../src/features/profile/ProfileSettingsView.tsx'
import type { ProfileView } from '../src/features/profile/profile-view.ts'
import { OverviewPage } from '../src/features/profiles/OverviewPage.tsx'
import {
  forgetProfileSettings, isAccessibleSettingsView, isProfileSettingsExpanded, lastProfileSettings,
  pruneProfileSettings, resolveConfigureView, setProfileSettingsExpanded, useProfileConfigure,
} from '../src/app/profile-configure.ts'
import { onShowTerminalTab, showTerminal } from '../src/features/terminal/index.ts'
import { runningShells } from '../src/features/terminal/registry.ts'
import { closeTerminal, knownTerminal } from '../src/features/terminal/sessions.ts'
import { api, type ExternalAppView, type ProfileDetail, type ProfileSummary } from '../src/shared/api.ts'
import { showInProfileBrowser } from '../src/shared/browser-pages.ts'
import { resetExternalAppsCacheForTests } from '../src/shared/external-apps-store.ts'
import { refreshProfiles } from '../src/shared/profiles-store.ts'
import { STORAGE_KEYS, readStored, removeStored } from '../src/shared/storage.ts'
import { buttonVariants } from '../src/shared/ui/button.tsx'

const noop = () => {}
const HOME = '/home/dev'

const observer = Object.getOwnPropertyDescriptor(globalThis, 'IntersectionObserver')
before(() => { Reflect.deleteProperty(globalThis, 'IntersectionObserver') })
after(() => { if (observer) Object.defineProperty(globalThis, 'IntersectionObserver', observer) })

const saved = {
  listProfiles: api.listProfiles,
  listFolders: api.listFolders,
  overview: api.overview,
  appSettings: api.appSettings,
  usage: api.usage,
  listExternalApps: api.listExternalApps,
  browserOpen: api.browserOpen,
  browserClose: api.browserClose,
  browserState: api.browserState,
  onBrowserState: api.onBrowserState,
  onBrowserPage: api.onBrowserPage,
  onBrowserPoppedOut: api.onBrowserPoppedOut,
  onBrowserDock: api.onBrowserDock,
  listVaultEntries: api.listVaultEntries,
  vaultTotpCode: api.vaultTotpCode,
  copyVaultField: api.copyVaultField,
  exitAddress: api.exitAddress,
  getProfile: api.getProfile,
  onPorts: api.onPorts,
  openTerminal: api.openTerminal,
  startMachine: api.startMachine,
  checkStartResources: api.checkStartResources,
}

afterEach(() => {
  Object.assign(api, saved)
  for (const id of ['hub3-dev', 'hub3-pb', 'hub3-other', 'hub3-stopped', 'client-a']) {
    dropProfile(id)
    runningShells.delete(id)
    runningShells.delete(`${id}#2`)
  }
  resetTerminalHeight()
  removeStored(STORAGE_KEYS.lastExternalEditor)
  resetExternalAppsCacheForTests()
  refreshProfiles()
})

function makeSummary(overrides: Partial<ProfileSummary> = {}): ProfileSummary {
  return {
    id: 'hub3-dev',
    name: 'Hub3 Dev',
    state: 'running',
    exit: 'system',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    projects: 0,
    browserCap: 'ready',
    agentsEnabled: true,
    components: ['browser'],
    location: 'local',
    ...overrides,
  }
}

describe('Hub Stage 3: Bottom multi-tab / split TerminalDrawer', () => {
  it('toggles via ProfileTopBar & Ctrl+~, creates/switches/closes tabs with CloseGuard, splits 50/50, maximizes, resizes, and hides preserving shells', async () => {
    const dev = makeSummary({ id: 'hub3-dev', name: 'Hub3 Dev', state: 'running' })
    api.listProfiles = async () => [dev]
    api.exitAddress = async () => ({ ip: '203.0.113.9', country: 'US' })
    api.getProfile = async () => ({ ...dev, ports: [] } as unknown as ProfileDetail)
    api.onPorts = () => noop
    refreshProfiles()

    function Harness() {
      const ws = useWorkspace(dev.id)
      useAppKeys({
        profile: dev.id,
        onToggleSidebar: noop,
        onSettings: noop,
        onProfile: noop,
        onNewProfile: noop,
        onSwitcher: noop,
      })
      return h('div', null,
        h(ProfileTopBar, {
          profileId: dev.id,
          profile: dev,
          surface: ws.surface,
          terminalOpen: ws.terminal.open,
          onFiles: () => workspaces.toggleFiles(dev.id),
          onBrowser: () => workspaces.toggleBrowser(dev.id),
          onTerminal: () => workspaces.toggleTerminal(dev.id),
          onReturnToHub: () => workspaces.showHub(dev.id),
        }),
        h(TerminalDrawer, { profile: dev.id, terminal: ws.terminal }),
        h(CloseGuard),
      )
    }

    renderUi(h(Harness))

    // Toggle open via ProfileTopBar Terminal button.
    const termBtn = screen.getByRole('button', { name: /Terminal/ })
    assert.equal(termBtn.getAttribute('aria-pressed'), 'false')
    await userClick(termBtn)
    assert.equal(termBtn.getAttribute('aria-pressed'), 'true')
    assert.ok(document.querySelector('[data-terminal-drawer]'))
    assert.ok(screen.getByRole('tab', { name: 'Terminal 1' }))

    // Toggle closed & back open via Ctrl+~ (`Ctrl+Backquote`).
    await act(async () => {
      fireEvent.keyDown(window, { code: 'Backquote', key: '`', ctrlKey: true, metaKey: false, altKey: false })
    })
    assert.equal(document.querySelector('[data-terminal-drawer]'), null)
    await act(async () => {
      fireEvent.keyDown(window, { code: 'Backquote', key: '`', ctrlKey: true, metaKey: false, altKey: false })
    })
    assert.ok(document.querySelector('[data-terminal-drawer]'))

    // 1-click Split auto-creates Terminal 2 and renders 2 side-by-side panes.
    const splitBtn = screen.getByRole('button', { name: 'Split terminal' })
    await userClick(splitBtn)
    assert.ok(document.querySelector('[data-terminal-split]'))
    assert.ok(document.querySelector('[data-terminal-pane="primary"][data-terminal-slot="1"]'))
    assert.ok(document.querySelector('[data-terminal-pane="split"][data-terminal-slot="2"]'))
    assert.equal(screen.getByRole('button', { name: 'Unsplit terminal' }).getAttribute('aria-pressed'), 'true')

    // Unsplit keeps both Terminal 1 and Terminal 2 alive in the tab strip.
    await userClick(screen.getByRole('button', { name: 'Unsplit terminal' }))
    assert.equal(document.querySelector('[data-terminal-split]'), null)
    assert.deepEqual(workspaceNow(dev.id).terminal.tabs, [1, 2])
    await userClick(screen.getByRole('tab', { name: 'Terminal 2' }))
    assert.equal(workspaceNow(dev.id).terminal.activeSlot, 2)

    // Create Terminal 3 with `+`.
    await userClick(screen.getByRole('button', { name: 'New terminal' }))
    assert.deepEqual(workspaceNow(dev.id).terminal.tabs, [1, 2, 3])
    assert.equal(workspaceNow(dev.id).terminal.activeSlot, 3)

    // Maximize 100% and Restore.
    await userClick(screen.getByRole('button', { name: 'Maximize terminal' }))
    assert.ok(document.querySelector('[data-terminal-drawer][data-terminal-maximized]'))
    assert.equal(document.querySelector('[data-terminal-resize-handle]'), null)
    await userClick(screen.getByRole('button', { name: 'Restore terminal size' }))
    assert.ok(document.querySelector('[data-terminal-resize-handle]'))

    // Resize handle clamps height to 160..75% and persists in STORAGE_KEYS.terminalHeight.
    assert.equal(clampTerminalHeight(80, 600), MIN_TERMINAL_HEIGHT)
    assert.equal(clampTerminalHeight(590, 600), 450)
    await act(async () => { setTerminalHeight(320, 800) })
    assert.equal(readStored(STORAGE_KEYS.terminalHeight), '320')
    await act(async () => { fireEvent.doubleClick(document.querySelector('[data-terminal-resize-handle]')!) })
    assert.equal(
      (document.querySelector('[data-terminal-drawer]') as HTMLElement).style.height,
      `${DEFAULT_TERMINAL_HEIGHT}px`,
    )

    // Hide (`×`) hides drawer without killing running tabs.
    await userClick(screen.getByRole('button', { name: 'Hide terminal' }))
    assert.equal(document.querySelector('[data-terminal-drawer]'), null)
    assert.deepEqual(workspaceNow(dev.id).terminal.tabs, [1, 2, 3])

    // Reopen and close a running shell tab -> triggers CloseGuard.
    await userClick(termBtn)
    runningShells.add(`${dev.id}#2`)
    await act(async () => { closeTerminalTab(dev.id, 2) })
    assert.ok(await screen.findByText('End the shell?'))
    await userClick(screen.getByRole('button', { name: 'End the shell' }))
    await waitFor(() => assert.deepEqual(workspaceNow(dev.id).terminal.tabs, [1, 3]))
  })

  it('auto-opens TerminalDrawer on onShowTerminalTab and keeps Escape inside TerminalDrawer from closing ProfileSettingsView', async () => {
    const openedProfiles: string[] = []
    const stop = onShowTerminalTab(id => {
      openedProfiles.push(id)
      workspaces.showTerminal(id)
    })
    try {
      await act(async () => { showTerminal('hub3-dev') })
      assert.deepEqual(openedProfiles, ['hub3-dev'])
      assert.equal(workspaceNow('hub3-dev').terminal.open, true)
      assert.equal(workspaceNow('hub3-dev').terminal.activeSlot, 1)
    } finally {
      stop()
    }

    let settingsClosed = 0
    const detail = {
      ...makeSummary({ id: 'hub3-dev', state: 'running', location: 'local' }),
      hostBuildEnabled: false,
      hostBuildMode: 'off' as const,
    } as unknown as ProfileDetail
    renderUi(h('div', null,
      h(ProfileSettingsView, {
        profile: detail,
        view: 'network',
        onSelect: noop,
        onClose: () => { settingsClosed += 1 },
      }, h('p', null, 'Network body')),
      h(TerminalDrawer, { profile: 'hub3-dev', terminal: workspaceNow('hub3-dev').terminal }),
    ))
    const termEl = document.querySelector('[data-terminal-drawer]') as HTMLElement
    await act(async () => { fireEvent.keyDown(termEl, { key: 'Escape', bubbles: true }) })
    assert.equal(settingsClosed, 0, 'Escape inside TerminalDrawer must not close ProfileSettingsView')

    await act(async () => { fireEvent.keyDown(document.body, { key: 'Escape', bubbles: true }) })
    assert.equal(settingsClosed, 1, 'Escape outside TerminalDrawer closes ProfileSettingsView')
  })

  it('disables Browser and Terminal on stopped VMs with hover hint and auto-reopens ended shells once running again', async () => {
    const startedIds: string[] = []
    const stoppedSummary = makeSummary({
      id: 'hub3-stopped', name: 'Stopped Box', state: 'running', components: ['browser'], browserCap: 'ready',
    })
    let currentState: 'stopped' | 'starting' | 'running' = 'running'
    api.listProfiles = async () => [{ ...stoppedSummary, state: currentState }]
    api.getProfile = async () => ({ ...stoppedSummary, state: currentState, ports: [] } as unknown as ProfileDetail)
    api.onPorts = () => noop
    api.checkStartResources = async () => ({ ok: true, warnings: [] })
    api.startMachine = async id => { startedIds.push(id) }
    refreshProfiles()

    function StoppedHarness() {
      const ws = useWorkspace(stoppedSummary.id)
      return h('div', null,
        h(ProfileTopBar, {
          profileId: stoppedSummary.id,
          surface: ws.surface,
          terminalOpen: ws.terminal.open,
          onBrowser: () => workspaces.toggleBrowser(stoppedSummary.id),
          onTerminal: () => workspaces.toggleTerminal(stoppedSummary.id),
        }),
        h(TerminalDrawer, { profile: stoppedSummary.id, terminal: ws.terminal }),
      )
    }

    renderUi(h(StoppedHarness))
    const termBtn = await screen.findByRole('button', { name: 'Terminal' }) as HTMLButtonElement
    const browserBtn = await screen.findByRole('button', { name: 'Browser' }) as HTMLButtonElement

    // 1. Open terminal while running -> wait for session, then mark it ended as when a VM stops.
    await userClick(termBtn)
    const firstSession = await waitFor(() => {
      const s = knownTerminal('hub3-stopped', 1)
      assert.ok(s)
      return s
    })
    firstSession.state = 'ended'

    // Hide drawer and stop the VM.
    await userClick(termBtn)
    currentState = 'stopped'
    refreshProfiles()
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Start' })))
    assert.equal(termBtn.disabled, true, 'Terminal button is disabled on a stopped VM')
    assert.equal(browserBtn.disabled, true, 'Browser button is disabled on a stopped VM')
    assert.equal(termBtn.parentElement?.getAttribute('data-slot'), 'tooltip-trigger', 'disabled Terminal stays wrapped in tooltip trigger')
    assert.equal(browserBtn.parentElement?.getAttribute('data-slot'), 'tooltip-trigger', 'disabled Browser stays wrapped in tooltip trigger')
    assert.deepEqual(startedIds, [], 'stopping never triggers auto-start')
    assert.equal(workspaceNow('hub3-stopped').terminal.open, false)

    // 2. Machine transitions back to running -> buttons re-enable and opening Terminal auto-reopens the stale ended session.
    currentState = 'running'
    refreshProfiles()
    await waitFor(() => assert.equal(termBtn.disabled, false))
    assert.equal(browserBtn.disabled, false)
    await userClick(termBtn)
    const reopenedSession = await waitFor(() => {
      const s = knownTerminal('hub3-stopped', 1)
      assert.ok(s && s !== firstSession)
      return s
    })
    assert.equal(reopenedSession.state, 'opening')
    assert.equal(screen.queryByText('The shell ended'), null)
    closeTerminal('hub3-stopped', 1)
    dropProfile('hub3-stopped')
  })
})

describe('Hub Stage 3: Full FilesWorkspace & 100% BrowserWorkspace', () => {
  it('toggles FilesWorkspace via ProfileTopBar, returns to Control Hub via profile name, and handles revealFile/focusFiles', async () => {
    const dev = makeSummary({ id: 'client-a', name: 'Client A', state: 'running' })
    api.exitAddress = async () => ({ ip: '203.0.113.10', country: 'DE' })
    api.getProfile = async () => ({ ...dev, ports: [] } as unknown as ProfileDetail)
    api.onPorts = () => noop

    function Harness() {
      const ws = useWorkspace('client-a')
      return h('div', null,
        h(ProfileTopBar, {
          profileId: 'client-a',
          profile: dev,
          surface: ws.surface,
          terminalOpen: ws.terminal.open,
          onFiles: () => workspaces.toggleFiles('client-a'),
          onReturnToHub: () => workspaces.showHub('client-a'),
        }),
        ws.surface === 'files' ? h(FilesWorkspace, { profile: 'client-a', files: ws.files }) : h('div', { 'data-hub': '' }, 'Hub'),
      )
    }

    renderUi(h(Harness))
    const filesBtn = screen.getByRole('button', { name: 'Explorer' })
    assert.equal(filesBtn.getAttribute('aria-pressed'), 'false')
    assert.ok(document.querySelector('[data-hub]'))

    // Click Files -> enters FilesWorkspace with aria-pressed="true".
    await userClick(filesBtn)
    assert.equal(filesBtn.getAttribute('aria-pressed'), 'true')
    assert.ok(document.querySelector('[data-files-workspace]'))
    assert.ok(screen.getByText('Select a file to preview or edit'))

    // Clicking profile name returns smoothly to Control Hub.
    await userClick(document.querySelector('[data-profile-name]') as HTMLElement)
    assert.equal(workspaceNow('client-a').surface, 'hub')
    assert.ok(document.querySelector('[data-hub]'))

    // focusFiles (⇧⌘F) enters Files mode and focuses filter input.
    await act(async () => { workspaces.focusFiles('client-a') })
    assert.equal(workspaceNow('client-a').surface, 'files')
    const filter = await screen.findByRole('textbox', { name: 'File filter' }, { timeout: 5000 })
    await waitFor(() => assert.equal(document.activeElement, filter))

    // revealFile opens tree path and selects it.
    await act(async () => { workspaces.revealFile('client-a', `${HOME}/main.rs`) })
    await waitFor(
      () => assert.equal(document.querySelector(`[data-tree-path="${HOME}/main.rs"]`)?.getAttribute('aria-selected'), 'true'),
      { timeout: 5000 },
    )
  })

  it('auto-enters 100% BrowserWorkspace for running Private Browser, preserves mode across profiles, opens URL via showInProfileBrowser, and renders BrowserVaultPopover', async () => {
    const openedUrls: Array<{ id?: string; url?: string }> = []
    const closedBrowsers: string[] = []
    const copiedVault: Array<[string, string, string]> = []
    api.browserOpen = async (id, url) => {
      openedUrls.push({ id, url })
      return { screen: [1920, 1080], avail: [1920, 1080], window: [0, 0, 1280, 800] }
    }
    api.browserClose = async id => { closedBrowsers.push(id) }
    api.browserState = async id => ({ id: id ?? 'hub3-pb', name: 'Private Surf', run: null, failed: null })
    api.onBrowserState = () => noop
    api.onBrowserPage = () => noop
    api.onBrowserPoppedOut = () => noop
    api.onBrowserDock = () => noop
    api.listVaultEntries = async () => [
      { id: 'v1', label: 'GitHub', username: 'alice', hasSecret: true, hasTotp: true, updatedAt: 1 },
    ]
    api.vaultTotpCode = async () => ({ code: '482910', remainingSecs: 25, periodSecs: 30 })
    api.copyVaultField = async (pid, eid, field) => { copiedVault.push([pid, eid, field]) }
    api.exitAddress = async () => ({ ip: '198.51.100.7', country: 'NL' })
    api.onPorts = () => noop

    const pb = makeSummary({
      id: 'hub3-pb', name: 'Private Surf', state: 'running', exit: 'tor',
      agentsEnabled: false, components: ['browser'], browserCap: 'ready', personaEnabled: true, vaultEnabled: true,
    })
    api.listProfiles = async () => [pb]
    api.getProfile = async () => ({ ...pb, ports: [] } as unknown as ProfileDetail)
    refreshProfiles()

    // Pure model check: autoEnterBrowser runs once, respects explicit user switch to hub/files.
    const auto = autoEnterBrowser(EMPTY_WORKSPACE)
    assert.equal(auto.surface, 'browser')
    const userPickedFiles = toggleFiles(EMPTY_WORKSPACE)
    assert.equal(autoEnterBrowser(userPickedFiles).surface, 'files')

    const navigated: string[] = []
    function Harness() {
      useBrowserPages(id => navigated.push(id))
      const ws = useWorkspace(pb.id)
      return h('div', null,
        h(ProfileTopBar, {
          profileId: pb.id,
          profile: pb,
          surface: ws.surface,
          onFiles: () => workspaces.toggleFiles(pb.id),
          onBrowser: () => workspaces.toggleBrowser(pb.id),
          onReturnToHub: () => workspaces.showHub(pb.id),
        }),
        ws.surface === 'browser'
          ? h(BrowserWorkspace, { profile: pb.id, browser: ws.browser })
          : h('div', { 'data-hub': '' }, 'Hub'),
      )
    }

    renderUi(h(Harness))

    // Simulate auto-enter for running Private Browser.
    await act(async () => { workspaces.autoEnterBrowser(pb.id) })
    await waitFor(() => assert.ok(document.querySelector('[data-browser-workspace]')))
    const browserBtn = screen.getByRole('button', { name: 'Browser' })
    assert.equal(browserBtn.getAttribute('aria-pressed'), 'true')

    // BrowserVaultPopover renders in 100% BrowserWorkspace and its clickable TOTP chip copies TOTP.
    await userClick(await screen.findByRole('button', { name: 'Vault' }))
    const totpChip = await screen.findByRole('button', { name: /482 910/ })
    await userClick(totpChip)
    await waitFor(() => assert.deepEqual(copiedVault, [['hub3-pb', 'v1', 'totp']]))

    // 1-click toggle back to Control Hub keeps guest browser alive (zero api.browserClose calls).
    await userClick(browserBtn)
    assert.equal(workspaceNow(pb.id).surface, 'hub')
    assert.deepEqual(closedBrowsers, [])

    // Auto-enter does NOT snap back once user explicitly switched to Hub.
    await act(async () => { workspaces.autoEnterBrowser(pb.id) })
    assert.equal(workspaceNow(pb.id).surface, 'hub')

    // showInProfileBrowser(id, url) opens BrowserWorkspace with that URL cleanly.
    await act(async () => { showInProfileBrowser(pb.id, 'https://anclav.example/session') })
    await waitFor(() => assert.ok(document.querySelector('[data-browser-workspace]')))
    await waitFor(() => assert.ok(openedUrls.some(o => o.id === pb.id && o.url === 'https://anclav.example/session')))
    assert.deepEqual(navigated, [pb.id])

    // Independent per-profile state: another profile stays in its own mode.
    await act(async () => { workspaces.toggleFiles('hub3-other') })
    assert.equal(workspaceNow('hub3-other').surface, 'files')
    assert.equal(workspaceNow(pb.id).surface, 'browser')
  })

  it('unmounts BrowserPane while the VM restarts and auto-reopens the browser once running again', async () => {
    let openCount = 0
    let currentState: 'running' | 'starting' | 'stopping' | 'stopped' = 'running'
    const prof = makeSummary({ id: 'hub3-dev', name: 'Restart Box', state: 'running', components: ['browser'], browserCap: 'ready' })
    api.listProfiles = async () => [{ ...prof, state: currentState }]
    api.browserOpen = async () => {
      openCount += 1
      return { screen: [1920, 1080], avail: [1920, 1080], window: [0, 0, 1280, 800] }
    }
    api.browserState = async id => ({ id: id ?? 'hub3-dev', name: 'Restart Box', run: null, failed: null })
    api.onBrowserState = () => noop
    api.onBrowserPage = () => noop
    api.listVaultEntries = async () => []
    refreshProfiles()

    renderUi(h(BrowserWorkspace, { profile: prof.id, browser: { requestSeq: 0 } }))
    await waitFor(() => assert.equal(openCount, 1))
    assert.ok(document.querySelector('[data-browser-surface]'))

    // VM begins restarting (`starting`): unmount BrowserPane and show loading skeleton.
    currentState = 'starting'
    refreshProfiles()
    await waitFor(() => assert.equal(document.querySelector('[data-browser-surface]') === null, true))
    assert.ok(screen.getByLabelText('Starting the browser'))

    // VM comes back `running`: remount BrowserPane and automatically call browserOpen again.
    currentState = 'running'
    refreshProfiles()
    await waitFor(() => assert.equal(openCount, 2))
    assert.ok(document.querySelector('[data-browser-surface]'))
  })
})

describe('Hub Stage 3: Live-preview polish (15 brand SVG icons, micro desktop buttons, Overview CPU %)', () => {
  it('renders recognizable brand SVG marks for all 15 external apps and prefers native PNG when present', () => {
    const allIds = [
      't3code', 'orca', 'herdr', 'opencode', 'claude', 'codex', 'cmux', 'superset',
      'antigravity', 'cursor', 'windsurf', 'kiro', 'vscode', 'vscodium', 'zed',
    ]
    for (const id of allIds) {
      const { container, unmount } = renderUi(h(ExternalAppIcon, { app: { id, kind: 'editor' } }))
      const glyph = container.querySelector(`[data-app-glyph="${id}"]`)
      assert.ok(glyph, `expected brand SVG glyph for ${id}`)
      assert.ok(container.querySelector('svg'), `expected svg for ${id}`)
      unmount()
    }

    const png = 'data:image/png;base64,AAAA'
    const { container } = renderUi(h(ExternalAppIcon, { app: { id: 'cursor', kind: 'editor', iconDataUrl: png } }))
    assert.equal(container.querySelector('img')?.getAttribute('src'), png, 'prefers native .app PNG when available')
  })

  it('opens ConnectEditorDialog with ExternalAppIcon brand glyphs from ProfileTopBar Connect app CTA and preserves desktop micro button sizing', async () => {
    assert.ok(buttonVariants({ size: 'micro' }).includes('sm:text-2xs'))
    assert.ok(buttonVariants({ size: 'micro' }).includes("sm:[&_svg:not([class*='size-'])]:size-3"))
    assert.ok(buttonVariants({ size: 'icon-micro' }).includes("sm:[&_svg:not([class*='size-'])]:size-3"))
    assert.ok(buttonVariants({ size: 'compact' }).includes('sm:text-xs'))

    const editors: ExternalAppView[] = [
      { id: 'cursor', title: 'Cursor', kind: 'editor', installed: true, directRemote: true },
      { id: 'vscode', title: 'VS Code', kind: 'editor', installed: true, directRemote: true },
      { id: 'herdr', title: 'herdr', kind: 'manager', installed: true, directRemote: false },
    ]
    api.listExternalApps = async () => editors
    api.listProjects = async () => []
    api.exitAddress = async () => ({ ip: '198.51.100.1', country: 'US' })
    api.usage = async () => ({ app: { memory: 50_000_000 }, total: { memory: 50_000_000 }, machines: {} })
    api.getProfile = async () => ({ ...makeSummary(), device: { user: 'dev' }, sshAlias: 'anclav-hub3-dev', ports: [] } as unknown as ProfileDetail)
    api.onPorts = () => noop

    const dev = makeSummary()
    renderUi(h(ProfileTopBar, { profileId: dev.id, profile: dev }))
    const primary = screen.getByRole('button', { name: 'Connect app' })
    assert.ok(primary.hasAttribute('data-editor-cta'))
    assert.equal(screen.queryByRole('button', { name: 'Choose editor' }), null)

    await userClick(primary)
    const cursorRow = await screen.findByRole('button', { name: /^Cursor/ })
    assert.ok(cursorRow.querySelector('[data-app-glyph="cursor"]'), 'dialog row renders Cursor brand glyph')
    const vscodeRow = screen.getByRole('button', { name: /^VS Code/ })
    assert.ok(vscodeRow.querySelector('[data-app-glyph="vscode"]'), 'dialog row renders VS Code brand glyph')
    const herdrRow = screen.getByRole('button', { name: /^herdr/ })
    assert.ok(herdrRow.querySelector('[data-app-glyph="herdr"]'), 'dialog row renders herdr brand glyph')
  })

  it('shows separate CPU % and RAM KPI cards in OverviewPage StatStrip', async () => {
    const runningProf = makeSummary({ id: 'hub3-dev', state: 'running' })
    api.listProfiles = async () => [runningProf]
    api.listFolders = async () => []
    api.appSettings = async () => ({
      menuBarIcon: true,
      toolAskAlert: 'notify',
      idle: { stop: true, stopMinutes: 30, giveBackMemory: true, browserSleep: true, browserSleepMinutes: 10, tabDiscard: true, tabDiscardMinutes: 15, batteryShorterIdle: true, batteryStopMinutes: 10, lowBatteryStopPercent: 0 },
      updateHarnesses: false,
      image: { version: '1.0.0', built: '2026-12-01', sizeMib: 512, kernel: '6.12' },
      oldImages: { count: 0, bytes: 0, removeOnImport: true },
      ssh: { writeConfig: false, configPath: '~/.ssh/config', includeLine: 'Include ~/.anclav/ssh_config' },
      mcpEnabled: false,
      mcpCliPath: '/usr/local/bin/anclav',
      privacy: { keepDays: 7, fileMib: 8, usedMib: 0, stripUploadMetadata: false },
      about: { version: '0.1.0', build: 'test' },
    })
    api.overview = async () => ({
      disk: { profiles: 2_000_000_000, images: 1_000_000_000 },
      days: [],
      profiles: [],
    })
    api.usage = async () => ({
      app: { memory: 50_000_000 },
      total: { memory: 500_000_000 },
      machines: { 'hub3-dev': { memory: 444 * 1024 ** 2, cpu: 3.4 } },
    })
    refreshProfiles()

    const { container } = renderUi(h(OverviewPage, { onOpen: noop, onNew: noop, onSwitcher: noop }))
    await waitFor(() => {
      const strip = container.querySelector('[data-slot="stat-strip"]')
      const text = (strip?.textContent ?? '').replace(/\u00A0/g, ' ')
      assert.ok(text.includes('CPU') && text.includes('3.4 %'), `expected CPU % in: ${text}`)
      assert.ok(text.includes('RAM') && text.includes('444 MB'), `expected RAM in: ${text}`)
      assert.equal(text.includes('anclav app'), false, 'no anclav app KPI card')
    }, { timeout: 3500 })
  })
})

describe('Hub Stage 3: Review regression guards', () => {
  it('unmaximizes TerminalDrawer on surface switches and guards hidden upper container + openProfile(id, shown) in App.tsx', () => {
    const maxedHub = toggleMaximizeTerminal(EMPTY_WORKSPACE)
    assert.equal(maxedHub.terminal.maximized, true)
    assert.equal(showHub(maxedHub).terminal.maximized, false, 'showHub unmaximizes')
    assert.equal(setSurface(maxedHub, 'files').terminal.maximized, false, 'setSurface unmaximizes')
    assert.equal(openBrowser(maxedHub, 'https://example.com', 1).terminal.maximized, false, 'openBrowser unmaximizes')
    assert.equal(openFile(maxedHub, '/home/dev/a.ts').terminal.maximized, false, 'openFile unmaximizes')

    const maxedFiles = toggleMaximizeTerminal(setSurface(EMPTY_WORKSPACE, 'files'))
    const revealedFiles = toggleFiles(maxedFiles)
    assert.equal(revealedFiles.surface, 'files', 'clicking Files while terminal covers Files reveals Files')
    assert.equal(revealedFiles.terminal.maximized, false)

    const maxedBrowser = toggleMaximizeTerminal(setSurface(EMPTY_WORKSPACE, 'browser'))
    const revealedBrowser = toggleBrowser(maxedBrowser)
    assert.equal(revealedBrowser.surface, 'browser', 'clicking Browser while terminal covers Browser reveals Browser')
    assert.equal(revealedBrowser.terminal.maximized, false)

    const appSrc = readFileSync(new URL('../src/app/App.tsx', import.meta.url), 'utf8')
    assert.match(appSrc, /<div\s+hidden=\{terminalMaximized\}/, 'upper workspace container carries hidden attribute while terminal is maximized')
    assert.match(appSrc, /if\s*\(shown\)\s*workspaces\.showHub\(id\)/, 'openProfile(id, shown) returns surface to hub before navigating to drawer section')
  })

  it('uses is-resizing-row with aria-valuemax and cleans up body class if TerminalDrawer unmounts mid-drag', async () => {
    await act(async () => { workspaces.toggleTerminal('hub3-dev') })
    const view = renderUi(h(TerminalDrawer, { profile: 'hub3-dev', terminal: workspaceNow('hub3-dev').terminal }))
    const handle = document.querySelector('[data-terminal-resize-handle]') as HTMLElement
    assert.ok(handle)
    assert.ok(Number(handle.getAttribute('aria-valuemax')) >= MIN_TERMINAL_HEIGHT)

    handle.setPointerCapture = noop
    await act(async () => { fireEvent.pointerDown(handle, { button: 0, clientY: 400, pointerId: 1 }) })
    assert.equal(document.body.classList.contains('is-resizing-row'), true)
    assert.equal(document.body.classList.contains('is-resizing'), false)

    view.unmount()
    assert.equal(document.body.classList.contains('is-resizing-row'), false, 'unmount clears is-resizing-row class')
  })

  it('auto-opens collapsed narrow tree in FilesWorkspace on focusFiles and revealFile', async () => {
    await act(async () => { workspaces.toggleFiles('client-a') })
    function Harness() {
      const ws = useWorkspace('client-a')
      return h(FilesWorkspace, { profile: 'client-a', files: ws.files })
    }
    renderUi(h(Harness))

    const treeToggle = screen.getByRole('button', { name: 'Explorer' })
    const treeAside = document.querySelector('[data-files-tree-column]') as HTMLElement
    assert.equal(treeToggle.getAttribute('aria-expanded'), 'true')

    await userClick(treeToggle)
    assert.equal(treeToggle.getAttribute('aria-expanded'), 'false')
    assert.ok(treeAside.className.includes('narrow:hidden'))

    await act(async () => { workspaces.focusFiles('client-a') })
    assert.equal(treeToggle.getAttribute('aria-expanded'), 'true', 'focusFiles re-opens collapsed narrow tree')
    assert.equal(treeAside.className.includes('narrow:hidden'), false)

    await userClick(treeToggle)
    assert.equal(treeToggle.getAttribute('aria-expanded'), 'false')
    await act(async () => { workspaces.revealFile('client-a', `${HOME}/main.rs`) })
    assert.equal(treeToggle.getAttribute('aria-expanded'), 'true', 'revealFile re-opens collapsed narrow tree')
  })

  it('toggles Profile Settings via ProfileTopBar Configure button from Control Hub, Files, and 100% Browser and shows WorkspacePortsChip on hub', async () => {
    const dev = makeSummary({
      id: 'hub3-dev', name: 'Hub3 Dev', state: 'running', location: 'local',
      agentsEnabled: true, components: ['browser'], browserCap: 'ready', vaultEnabled: false, personaEnabled: false,
    })
    const pbNoProjects = makeSummary({
      id: 'hub3-pb', name: 'Private Surf', state: 'running', location: 'local',
      agentsEnabled: false, components: ['browser'], browserCap: 'ready', projects: 0,
    })
    const remoteProf = makeSummary({
      id: 'hub3-remote', name: 'Remote', state: 'running', location: 'server',
      agentsEnabled: false, components: [], browserCap: 'onServer',
    })

    // Pure accessibility + Configure destination rules:
    assert.equal(isAccessibleSettingsView('providers', pbNoProjects), false, 'disabled AI Agents rejected')
    assert.equal(isAccessibleSettingsView('vault', dev), false, 'disabled Vault rejected')
    assert.equal(isAccessibleSettingsView('host-build', pbNoProjects), false, 'Private Browser (0 projects) rejects host-build')
    assert.equal(isAccessibleSettingsView('ports', remoteProf), false, 'remote server rejects local ports')
    assert.equal(isAccessibleSettingsView('browser', dev), true)
    assert.equal(isAccessibleSettingsView('host-build', dev), true, 'Computer bridge accessible for local AI profile')
    assert.equal(isAccessibleSettingsView('host-build', remoteProf), true, 'Computer bridge accessible for remote Clean Linux profile')

    assert.equal(resolveConfigureView({ configuring: false, view: 'overview', surface: 'hub', profile: dev }), 'network')
    assert.equal(resolveConfigureView({ configuring: false, view: 'overview', surface: 'hub', lastSection: 'system', profile: dev }), 'system')
    assert.equal(resolveConfigureView({ configuring: false, view: 'overview', surface: 'hub', lastSection: 'vault', profile: dev }), 'network', 'inaccessible lastSection falls back to network')
    assert.equal(resolveConfigureView({ configuring: false, view: 'providers', surface: 'files', lastSection: 'vault', profile: pbNoProjects }), 'network', 'disabled view & lastSection fall back to network without bounce loop')
    assert.equal(resolveConfigureView({ configuring: false, view: 'system', surface: 'browser', lastSection: 'ports', profile: dev }), 'browser', 'Browser surface prioritizes browser settings over stale view')
    assert.equal(resolveConfigureView({ configuring: true, view: 'network', surface: 'hub', profile: dev }), 'overview')

    api.listProfiles = async () => [dev]
    api.exitAddress = async () => ({ ip: '198.51.100.7', country: 'US' })
    api.usage = async () => ({ app: { memory: 1 }, total: { memory: 1 }, machines: {} })
    api.getProfile = async () => ({
      ...dev,
      ports: [
        { guestPort: 3000, hostPort: 3000, listening: false, pinned: true },
        { guestPort: 8080, hostPort: undefined, listening: true, pinned: false },
      ],
    } as unknown as ProfileDetail)
    api.onPorts = () => noop
    refreshProfiles()

    function ConfigureHarness() {
      const ws = useWorkspace(dev.id)
      const [view, setView] = useState<ProfileView>('overview')
      const { configuring, settingsExpanded, toggleConfigure } = useProfileConfigure(
        dev.id,
        view,
        ws.surface,
        ws.terminal.open && ws.terminal.maximized,
        (_id, next) => setView(next),
        workspaces.showHub,
      )
      return h('div', null,
        h(ProfileTopBar, {
          profileId: dev.id,
          profile: dev,
          surface: ws.surface,
          terminalOpen: ws.terminal.open,
          configuring,
          onFiles: () => workspaces.toggleFiles(dev.id),
          onBrowser: () => workspaces.toggleBrowser(dev.id),
          onConfigure: () => toggleConfigure(dev.id),
          onReturnToHub: () => workspaces.showHub(dev.id),
        }),
        h('button', { type: 'button', onClick: () => setView('system') }, 'Go system'),
        h('button', { type: 'button', onClick: () => setProfileSettingsExpanded(dev.id, false) }, 'Dock drawer'),
        h('div', { 'data-state': `${ws.surface}:${view}:${settingsExpanded ? 'full' : 'drawer'}` }),
      )
    }

    const { container } = renderUi(h(ConfigureHarness))
    // WorkspacePortsChip is rendered unconditionally on Control Hub too (`2 ports`).
    const portsChip = await screen.findByRole('button', { name: /^Forwarded ports: / })
    assert.ok(portsChip.textContent?.includes('2 ports'))

    const cfgBtn = screen.getByRole('button', { name: 'Profile settings' })
    assert.equal(cfgBtn.getAttribute('aria-pressed'), 'false')

    // Control Hub -> Configure opens Full-Screen Network directly; clicking Configure again returns to Control Hub.
    await userClick(cfgBtn)
    assert.equal(cfgBtn.getAttribute('aria-pressed'), 'true')
    assert.equal(container.querySelector('[data-state]')?.getAttribute('data-state'), 'hub:network:full')
    assert.equal(lastProfileSettings(dev.id), 'network')
    assert.equal(isProfileSettingsExpanded(dev.id), true)
    await userClick(cfgBtn)
    assert.equal(cfgBtn.getAttribute('aria-pressed'), 'false')
    assert.equal(container.querySelector('[data-state]')?.getAttribute('data-state'), 'hub:overview:drawer')
    assert.equal(isProfileSettingsExpanded(dev.id), false)

    // From Files -> Configure returns to hub and opens Full-Screen Profile Settings directly.
    await userClick(screen.getByRole('button', { name: 'Explorer' }))
    assert.equal(container.querySelector('[data-state]')?.getAttribute('data-state'), 'files:overview:drawer')
    await userClick(cfgBtn)
    assert.equal(container.querySelector('[data-state]')?.getAttribute('data-state'), 'hub:network:full')
    assert.equal(cfgBtn.getAttribute('aria-pressed'), 'true')

    // Docking as drawer clears aria-pressed, and clicking Configure promotes it back to Full Screen.
    await userClick(screen.getByRole('button', { name: 'Dock drawer' }))
    assert.equal(cfgBtn.getAttribute('aria-pressed'), 'false')
    await userClick(cfgBtn)
    assert.equal(container.querySelector('[data-state]')?.getAttribute('data-state'), 'hub:network:full')
    assert.equal(cfgBtn.getAttribute('aria-pressed'), 'true')

    // Even with stale `view === 'system'`, entering 100% Browser -> Configure opens Full-Screen `browser` settings.
    await userClick(screen.getByRole('button', { name: 'Go system' }))
    assert.equal(lastProfileSettings(dev.id), 'system')
    await userClick(screen.getByRole('button', { name: 'Browser' }))
    assert.equal(container.querySelector('[data-state]')?.getAttribute('data-state'), 'browser:system:full')
    await userClick(cfgBtn)
    assert.equal(container.querySelector('[data-state]')?.getAttribute('data-state'), 'hub:browser:full')
    assert.equal(cfgBtn.getAttribute('aria-pressed'), 'true')

    // Profile deletion / prune removes remembered Profile Settings & expanded state without leaking memory.
    pruneProfileSettings(new Set(['other-profile']))
    assert.equal(lastProfileSettings(dev.id), undefined, 'pruneProfileSettings removes deleted profile id')
    assert.equal(isProfileSettingsExpanded(dev.id), false, 'pruneProfileSettings clears expanded flag')
    // Re-seed via view effect and verify followProfiles cleans up too.
    await userClick(screen.getByRole('button', { name: 'Go system' }))
    setProfileSettingsExpanded(dev.id, true)
    assert.equal(lastProfileSettings(dev.id), 'system')
    assert.equal(isProfileSettingsExpanded(dev.id), true)
    followProfiles(new Set(['still-alive']))
    assert.equal(lastProfileSettings(dev.id), undefined, 'followProfiles prunes stale profile settings')
    assert.equal(isProfileSettingsExpanded(dev.id), false, 'followProfiles prunes stale expanded flag')
    forgetProfileSettings(dev.id)
  })
})
