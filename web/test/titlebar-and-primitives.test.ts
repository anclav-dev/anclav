/* Titlebar & primitives UI tests: unified macOS titlebar (no separate 28 px dragbar,
   no empty WorkspaceTopBar on Settings or covering WorkArea, flush Settings
   sidebar nav, WorkArea tab bar ports + tools panel controls) and upgraded
   base primitives (native pill Switch, recessed ToggleGroup, translucent
   secondary Badge, muted SettingsNote, crisp input focus, WCAG AA brand accent,
   no window-focus-wake / tab-focus-pulse animations). */
import { strict as assert } from 'node:assert'
import { readFileSync } from 'node:fs'
import { afterEach, describe, it } from 'node:test'

import { h, fireEvent, renderUi, screen, userClick, waitFor } from './render.ts'
import { AppSidebar } from '../src/app/AppSidebar.tsx'
import { PageView } from '../src/app/PageView.tsx'
import { PanelEdge } from '../src/app/PanelEdge.tsx'
import { ProfileTopBar } from '../src/app/ProfileTopBar.tsx'
import { SidebarToggle } from '../src/app/SidebarToggle.tsx'
import { WorkspaceTopBar } from '../src/app/WorkspaceTopBar.tsx'
import { OVERVIEW, SETTINGS } from '../src/app/tabs.ts'
import { dropProfile } from '../src/app/workspace-mode-store.ts'
import { SettingsPage } from '../src/features/settings/components/SettingsPage.tsx'
import { api, type AppSettings, type ProfileDetail } from '../src/shared/api.ts'
import { contrastRatio, DEFAULT_ACCENT } from '../src/shared/color-math.ts'
import {
  SIDEBAR, effectiveSidebarWidth, responsiveSidebarWidth, saveWidth, storedWidth,
} from '../src/shared/lib/panel-size.ts'
import { Badge } from '../src/shared/ui/badge.tsx'
import { Input } from '../src/shared/ui/input.tsx'
import { SettingsNote } from '../src/shared/ui/settings/settings-layout.tsx'
import { Switch } from '../src/shared/ui/switch.tsx'
import { Toggle, ToggleGroup } from '../src/shared/ui/toggle-group.tsx'

const noop = () => {}

const savedApi = {
  appSettings: api.appSettings,
  getProfile: api.getProfile,
  onPorts: api.onPorts,
}

afterEach(() => {
  Object.assign(api, savedApi)
  dropProfile('titlebar-vm')
  window.location.hash = ''
})

function stubSettings(): AppSettings {
  return {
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
  }
}

describe('Unified native macOS titlebar & chrome elimination', () => {
  const read = (rel: string) => readFileSync(new URL(rel, import.meta.url), 'utf8')

  it('removes desktop dragbar strip and window-focus-wake animation completely', () => {
    const appSrc = read('../src/app/App.tsx')
    const desktopCss = read('../src/styles/desktop.css')
    const tokensCss = read('../src/styles/design-tokens.css')
    const appearanceCss = read('../src/styles/appearance.css')

    assert.doesNotMatch(appSrc, /data-desktop-dragbar|WindowFocusWake/)
    assert.doesNotMatch(desktopCss, /data-desktop-dragbar|data-window-wake|desktop-titlebar-height/)
    assert.match(desktopCss, /@media\s*\(min-width:\s*901px\)\s*\{[\s\S]*html\[data-desktop="mac"\]:not\(\[data-fullscreen\]\)\s+\[data-desktop-titlebar\]/)
    assert.match(desktopCss, /html\[data-desktop="mac"\]:not\(\[data-fullscreen\]\)\s+\[data-app-frame\]:has\(\[data-sidebar-look="rail"\]\)\s*\{[^}]*grid-template-columns:\s*84px\s+minmax\(0,\s*1fr\);/)
    assert.match(desktopCss, /html\[data-desktop="mac"\]:not\(\[data-fullscreen\]\)\s+\[data-sidebar-rail\]\s*\{[^}]*width:\s*84px;/)
    assert.doesNotMatch(desktopCss, /\[data-sidebar-look="rail"\]\)\s+\[data-settings-nav-drag\]/)
    assert.match(desktopCss, /html\[data-desktop="mac"\]:not\(\[data-fullscreen\]\)\s+\[data-desktop-collapsed-toggle\]\s*\{[^}]*left:\s*var\(--desktop-traffic-lights-inset\);/)
    assert.doesNotMatch(tokensCss, /window-focus-wake|data-window-wake|tab-focus-pulse/)
    assert.doesNotMatch(appearanceCss, /data-window-wake/)
    // Peek stabilization: App uses `folded` (not `rescue`) for bar presence and insets.
    assert.match(appSrc, /showWorkspaceBar\s*=[^;\n]*folded\b/)
    assert.match(appSrc, /<ProfileTopBar[\s\S]*rescue=\{folded\}/)
    assert.match(appSrc, /<WorkspaceTopBar[\s\S]*rescue=\{folded\}/)
    assert.doesNotMatch(appSrc, /RightPanel|WorkArea/, 'legacy RightPanel and WorkArea chrome removed')
    assert.match(desktopCss, /places them at 16, 22/)
    assert.match(desktopCss, /--desktop-traffic-lights-inset:\s*84px;/)
    assert.match(desktopCss, /\[data-desktop-titlebar\]\s+\[data-wordmark\]\s*\{[^}]*gap:\s*6px;/)
    assert.match(desktopCss, /\[data-desktop-titlebar\]\s+\[data-slot="button"\],\s*\[data-desktop-collapsed-toggle\]\s+\[data-slot="button"\]\s*\{[^}]*width:\s*24px;[^}]*height:\s*24px;/)
    const windowRs = read('../../apps/desktop/src/window.rs')
    assert.match(windowRs, /LogicalPosition::new\(16\.0,\s*22\.0\)/)
    assert.match(windowRs, /const BACKGROUND:\s*Color\s*=\s*Color\(20,\s*20,\s*20,\s*255\);/)
    assert.doesNotMatch(windowRs, /28 px strip/)
    // No stale #dd6300 hex in docs/DESIGN.md.
    assert.doesNotMatch(read('../../docs/DESIGN.md'), /#dd6300/i)
  })

  it('renders AppSidebar header with wordmark, data-tauri-drag-region, collapse toggle, and quiet New profile button, plus adaptive sidebar width and PanelEdge 35% cap', () => {
    assert.equal(SIDEBAR.min, 232)
    assert.equal(SIDEBAR.width, 236)
    assert.equal(SIDEBAR.max, 360)
    assert.equal(responsiveSidebarWidth(920), 232)
    assert.equal(responsiveSidebarWidth(1100), 232)
    assert.equal(responsiveSidebarWidth(1280), 237)
    assert.equal(responsiveSidebarWidth(1440), 256)
    assert.equal(responsiveSidebarWidth(1920), 256)
    // Stored custom width is respected on wide screens and visually capped at 35% on narrow windows without overwriting storage.
    saveWidth(SIDEBAR, 340)
    try {
      assert.equal(effectiveSidebarWidth(1440), 340)
      assert.equal(effectiveSidebarWidth(920), 322)
      assert.equal(storedWidth(SIDEBAR), 340)
    } finally {
      saveWidth(SIDEBAR, null)
    }

    // PanelEdge drag and keyboard stepping obey the 35% viewport cap on 901–1028px windows.
    const origWidth = window.innerWidth
    Object.defineProperty(window, 'innerWidth', { value: 920, configurable: true })
    try {
      const edgeView = renderUi(h(PanelEdge, { panel: SIDEBAR, side: 'end', label: 'Sidebar width' }))
      const sep = edgeView.container.querySelector('[role="separator"]') as HTMLElement
      sep.setPointerCapture = () => {}
      fireEvent.pointerDown(sep, { button: 0, clientX: 236, pointerId: 1 })
      fireEvent.pointerMove(sep, { clientX: 500, pointerId: 1 })
      assert.equal(document.documentElement.style.getPropertyValue('--app-sidebar-width'), '322px')
      fireEvent.pointerUp(sep, { pointerId: 1 })
      assert.equal(storedWidth(SIDEBAR), 322)
      fireEvent.keyDown(sep, { key: 'ArrowRight' })
      assert.equal(storedWidth(SIDEBAR), 322)
      edgeView.unmount()
    } finally {
      saveWidth(SIDEBAR, null)
      Object.defineProperty(window, 'innerWidth', { value: origWidth, configurable: true })
    }

    const { container } = renderUi(h(AppSidebar, {
      tab: 'overview',
      selectedTab: 'overview',
      mainTabs: [OVERVIEW],
      bottomTabs: [SETTINGS],
      list: h('div', null, 'profiles'),
      onPick: noop,
      onStep: noop,
      onHome: noop,
      onNewProfile: noop,
      onToggleCollapsed: noop,
    }))
    const titlebar = container.querySelector('[data-desktop-titlebar]')
    assert.ok(titlebar)
    assert.equal(titlebar.hasAttribute('data-tauri-drag-region'), true)
    assert.ok(titlebar.className.includes('justify-between'))
    const buttons = titlebar.querySelectorAll('button')
    assert.equal(buttons.length, 3)
    assert.equal(buttons[0]?.getAttribute('aria-label'), 'Hide the sidebar')
    assert.equal(buttons[1]?.getAttribute('aria-label'), 'anclav — overview')
    assert.ok(buttons[1]?.textContent?.includes('anclav'))
    assert.equal(buttons[2]?.getAttribute('aria-label'), 'New profile')
    const narrowBar = container.querySelector('[data-desktop-narrow-bar]')
    assert.ok(narrowBar && narrowBar.className.includes('h-(--workspace-topbar-height)'), 'narrow header aligns with 44px traffic lights')
    assert.equal(narrowBar.className.includes('h-12'), false)
  })

  it('hides WorkspaceTopBar on narrow windows, renders pending Session transfer quietly in AppSidebar, and hosts Ports chip + rescue inset in ProfileTopBar', async () => {
    const emptyBar = renderUi(h(WorkspaceTopBar, { rescue: true }))
    assert.ok(emptyBar.container.querySelector('[data-workspace-bar]')?.className.includes('narrow:hidden'))
    emptyBar.unmount()

    let transferOpened = 0
    const noPendingSidebar = renderUi(h(AppSidebar, {
      tab: 'overview',
      selectedTab: 'overview',
      mainTabs: [OVERVIEW],
      bottomTabs: [SETTINGS],
      list: h('div', null, 'profiles'),
      pendingTransferCount: 0,
      onOpenTransfer: () => { transferOpened += 1 },
      onPick: noop,
      onStep: noop,
      onHome: noop,
    }))
    assert.equal(noPendingSidebar.container.querySelector('[data-pending-transfer]'), null, 'hidden at 0 pending transfers')
    assert.equal(noPendingSidebar.container.querySelector('[data-narrow-menu-attention]'), null)
    noPendingSidebar.unmount()

    const pendingSidebar = renderUi(h(AppSidebar, {
      tab: 'overview',
      selectedTab: 'overview',
      mainTabs: [OVERVIEW],
      bottomTabs: [SETTINGS],
      list: h('div', null, 'profiles'),
      pendingTransferCount: 2,
      onOpenTransfer: () => { transferOpened += 1 },
      onPick: noop,
      onStep: noop,
      onHome: noop,
    }))
    const transferBtn = pendingSidebar.container.querySelector('[data-pending-transfer]') as HTMLElement
    assert.ok(transferBtn && transferBtn.textContent?.includes('Session transfer') && transferBtn.textContent?.includes('2'))
    assert.ok(pendingSidebar.container.querySelector('[data-narrow-menu-attention]'), 'narrow Menu surfaces attention dot')
    assert.ok(pendingSidebar.container.querySelector('[data-desktop-narrow-bar] button')?.getAttribute('aria-label')?.includes('Session transfer'))
    await userClick(transferBtn)
    assert.equal(transferOpened, 1)
    pendingSidebar.unmount()

    const collapsedToggle = renderUi(h(SidebarToggle, { collapsed: true, attentionCount: 2, onToggle: noop }))
    assert.ok(collapsedToggle.container.querySelector('[data-sidebar-attention]'), 'collapsed SidebarToggle surfaces attention dot')
    assert.ok(collapsedToggle.container.querySelector('button')?.getAttribute('aria-label')?.includes('Session transfer'))
    collapsedToggle.unmount()

    const quietToggle = renderUi(h(SidebarToggle, { collapsed: true, attentionCount: 0, onToggle: noop }))
    assert.equal(quietToggle.container.querySelector('[data-sidebar-attention]'), null)
    quietToggle.unmount()

    api.getProfile = async () => ({
      id: 'titlebar-vm',
      ports: [{ guestPort: 5173, process: 'vite', hostPort: 5173, pinned: false, listening: true }],
    } as unknown as ProfileDetail)
    api.onPorts = () => () => {}

    let toggled = 0
    let configured = 0
    const { container } = renderUi(h(ProfileTopBar, {
      profileId: 'titlebar-vm',
      profile: {
        id: 'titlebar-vm', name: 'Titlebar VM', state: 'running', exit: 'system',
        hardware: { cpu: 'Neoverse-N1', cores: 2, memoryMib: 2048 }, projects: 0,
      },
      rescue: true,
      surface: 'hub',
      onFiles: () => { toggled += 1 },
      onConfigure: () => { configured += 1 },
    }))

    const bar = container.querySelector('[data-profile-topbar]')
    assert.ok(bar && bar.hasAttribute('data-tauri-drag-region') && bar.hasAttribute('data-rescue-inset'))
    assert.ok(await screen.findByRole('button', { name: /^Forwarded ports: / }))
    await userClick(screen.getByRole('button', { name: 'Explorer' }))
    await userClick(screen.getByRole('button', { name: 'Profile settings' }))
    assert.equal(toggled, 1)
    assert.equal(configured, 1)
  })

  it('docks SettingsSidebarNav flush full-height without outer max-w-280 wrapper and drags header', async () => {
    window.location.hash = '#settings/general'
    api.appSettings = async () => stubSettings()

    const { container } = renderUi(h(PageView, {
      tab: 'settings',
      profile: null,
      view: null,
      transfer: null,
      transferProfile: null,
      hidden: false,
      onProfile: noop,
      onView: noop,
      onDeleted: noop,
      onNewProfile: noop,
      onSwitcher: noop,
      onTransfer: noop,
      onOpenExtensionSettings: noop,
      onOpenSecretsSettings: noop,
      onOverview: noop,
      onSetupImage: noop,
      imageRev: 0,
    }))

    const main = container.querySelector('#panel-settings')
    assert.ok(main)
    assert.equal(main.className.includes('max-w-280'), false, 'Settings must not be wrapped in max-w-280')
    assert.equal(main.className.includes('px-8'), false, 'Settings outer main must not carry horizontal padding')

    const nav = await waitFor(() => {
      const el = container.querySelector('[data-settings-nav]')
      assert.ok(el)
      return el
    })
    assert.ok(nav.className.includes('border-r'))
    assert.ok(nav.className.includes('h-full'))
    assert.ok(nav.className.includes('overflow-hidden'), 'outer Settings nav pins drag zone at y=0')
    assert.equal(nav.className.includes('max-md:'), false, 'Settings nav uses fixed 900px narrow breakpoint, not rem-scaled max-md')
    const navScroll = container.querySelector('[data-settings-nav-scroll]')
    assert.ok(navScroll && navScroll.className.includes('overflow-y-auto'))

    const header = container.querySelector('header[data-tauri-drag-region]')
    assert.ok(header)
    assert.ok(header.className.includes('px-8'))

    const scrollInner = container.querySelector('[data-settings-page-scroll] > div')
    assert.ok(scrollInner)
    assert.ok(scrollInner.className.includes('max-w-3xl'))
    assert.ok(scrollInner.className.includes('mx-auto'))
    await screen.findByRole('switch', { name: 'Show the icon in the system tray' })
  })

  it('renders SettingsPage standalone', async () => {
    window.location.hash = '#settings/general'
    api.appSettings = async () => stubSettings()
    const { container } = renderUi(h(SettingsPage))
    assert.ok(container.querySelector('header[data-tauri-drag-region]'))
    assert.ok(container.querySelector('[data-settings-nav]'))
    await screen.findByRole('switch', { name: 'Show the icon in the system tray' })
  })
})

describe('Core primitives & WCAG AA brand contrast', () => {
  const read = (rel: string) => readFileSync(new URL(rel, import.meta.url), 'utf8')

  it('uses distinct sidebar contrast tokens and WCAG AA deep orange primary CTA in theme.css', () => {
    const theme = read('../src/styles/theme.css')
    assert.match(theme, /--brand-accent:\s*oklch\(0\.57 0\.175 45\);/)
    assert.match(theme, /--brand-accent-foreground:\s*#ffffff;/)
    assert.match(theme, /--sidebar:\s*#080808;/)
    assert.match(theme, /--sidebar-row-hover:\s*rgb\(255 255 255 \/ 5%\);/)
    assert.match(theme, /--sidebar-row-selected:\s*rgb\(255 255 255 \/ 9%\);/)
    assert.match(theme, /--app-sidebar-width:\s*236px;/)
    assert.match(theme, /--workspace-topbar-height:\s*44px;/)
    assert.match(theme, /--text-wordmark:\s*16px;/)
    assert.ok(contrastRatio(DEFAULT_ACCENT, '#ffffff') >= 4.5)
  })

  it('renders Switch as a native macOS pill with expanded hit-area and white circular knob', () => {
    const { container } = renderUi(h('div', null,
      h(Switch, { 'aria-label': 'Default switch' }),
      h(Switch, { size: 'sm', 'aria-label': 'Small switch' }),
    ))
    const [def, sm] = container.querySelectorAll('[data-slot="switch"]')
    assert.ok(def && sm)
    assert.ok(def.className.includes('rounded-full') && def.className.includes('w-7') && def.className.includes('h-4'))
    assert.ok(def.className.includes('after:-inset-1.5'))
    assert.ok(sm.className.includes('rounded-full') && sm.className.includes('w-6') && sm.className.includes('h-3.5'))
    const thumb = def.querySelector('[data-slot="switch-thumb"]')
    assert.ok(thumb && thumb.className.includes('rounded-full') && thumb.className.includes('bg-switch-thumb'))
  })

  it('renders ToggleGroup with recessed track and raised active segment, translucent secondary Badge, muted SettingsNote, and crisp Input focus', () => {
    const { container } = renderUi(h('div', null,
      h(ToggleGroup, { value: ['a'] },
        h(Toggle, { value: 'a' }, 'Alpha'),
        h(Toggle, { value: 'b' }, 'Beta'),
      ),
      h(Badge, { variant: 'secondary' }, '3'),
      h(SettingsNote, null, 'Empty hint'),
      h(Input, { 'aria-label': 'Sample field' }),
    ))
    const group = container.querySelector('[data-slot="toggle-group"]')
    assert.ok(group && group.className.includes('bg-card/80') && group.className.includes('p-0.5') && group.className.includes('border-border/60'))
    const toggle = container.querySelector('[data-slot="toggle"]')
    assert.ok(toggle && toggle.className.includes('data-pressed:bg-accent'))
    const badge = container.querySelector('[data-slot="badge"]')
    assert.ok(badge && badge.className.includes('bg-foreground/8'))
    const note = screen.getByText('Empty hint')
    assert.ok(note.className.includes('text-xs') && note.className.includes('text-muted-foreground'))
    const inputControl = container.querySelector('[data-slot="input-control"]')
    assert.ok(inputControl && inputControl.className.includes('focus-within:border-foreground/50'))
  })
})
