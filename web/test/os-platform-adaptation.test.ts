/* Cross-platform OS adaptation tests covering Windows, Linux, and macOS:
   external app connect guides & chip tokenization, keyboard shortcuts &
   Terminal/FilePreview guards, OS file manager labels, proxy hints, Linux
   system tray wording, macOS font auto-copy guard, and Keychain/SSH path labels. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { pickOption } from './new-profile-fixtures.ts'
import { LookAndFeelStep } from '../src/app/OnboardingLookStep.tsx'
import { PreviewPane } from '../src/features/files/FilePreview.tsx'
import { BrowserSection } from '../src/features/profile/BrowserSection.tsx'
import { DirectoryPicker } from '../src/features/profile/DirectoryPicker.tsx'
import { GuideStepText } from '../src/features/profile/GuideStepText.tsx'
import { ImportHostConfigsDialog } from '../src/features/profile/ImportHostConfigsDialog.tsx'
import { appGuide } from '../src/features/profile/connect-editor-model.ts'
import { GeneralSettings } from '../src/features/settings/components/AppSections.tsx'
import { DiscoveredServersSection } from '../src/features/settings/components/DiscoveredServersSection.tsx'
import { ServerMore } from '../src/features/settings/components/ServerMore.tsx'
import { TerminalSettingsSection } from '../src/features/settings/components/TerminalSections.tsx'
import { editKeyOptions } from '../src/features/settings/components/edit-server-form.ts'
import {
  api, type AppSettings, type BrowserSettingsView, type ExternalAppView, type ProfileDetail, type ServerView,
} from '../src/shared/api.ts'
import { DEFAULT_APPEARANCE } from '../src/shared/appearance.ts'
import { describe as describeCoreError } from '../src/shared/core-errors.ts'
import { shortcutParts } from '../src/shared/lib/keybindings.ts'

const WIN_UA = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Edg/131.0.0.0'
const LINUX_UA = 'Mozilla/5.0 (X11; Ubuntu; Linux x86_64) AppleWebKit/605.1.15 Safari/605.1.15'
const MAC_UA = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 Safari/605.1.15'

const saved = {
  userAgent: Object.getOwnPropertyDescriptor(navigator, 'userAgent'),
  terminalSettings: api.terminalSettings,
  terminalFonts: api.terminalFonts,
  onTerminalSettings: api.onTerminalSettings,
  filesPreview: api.filesPreview,
  listHostDirs: api.listHostDirs,
  browserSettings: api.browserSettings,
  deviceChoices: api.deviceChoices,
  changeBrowser: api.changeBrowser,
  takeBrowserFonts: api.takeBrowserFonts,
  discoverHostProviderConfigs: api.discoverHostProviderConfigs,
}

afterEach(() => {
  if (saved.userAgent) Object.defineProperty(navigator, 'userAgent', saved.userAgent)
  else delete (navigator as { userAgent?: string }).userAgent
  api.terminalSettings = saved.terminalSettings
  api.terminalFonts = saved.terminalFonts
  api.onTerminalSettings = saved.onTerminalSettings
  api.filesPreview = saved.filesPreview
  api.listHostDirs = saved.listHostDirs
  api.browserSettings = saved.browserSettings
  api.deviceChoices = saved.deviceChoices
  api.changeBrowser = saved.changeBrowser
  api.takeBrowserFonts = saved.takeBrowserFonts
  api.discoverHostProviderConfigs = saved.discoverHostProviderConfigs
})

function setUa(ua: string) {
  Object.defineProperty(navigator, 'userAgent', { value: ua, configurable: true })
}

const mgr = (id: string, title: string): ExternalAppView => ({
  id, title, kind: 'manager', installed: true, directRemote: false,
})

function sampleProfile(): ProfileDetail {
  return {
    id: 'work', name: 'Work', state: 'running', exit: 'none',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    projects: 0, browserCap: 'ready', sshAlias: 'anclav-work', sshConfigEnabled: true,
    location: 'local', encrypted: false, hostBuildEnabled: false, hostBuildMode: 'off',
    exitPin: { mode: 'off' }, components: ['browser'], stale: false, exitChanged: false, outdated: false,
    personaEnabled: true,
    device: {
      hostname: 'debian-1a2b', user: 'dev', cpu: 'neoverse-n1', timezone: 'UTC', locale: 'en_US.UTF-8',
      mac: '52:54:00:01:02:03', machineId: '0123456789abcdef0123456789abcdef', diskSerial: 'disk001',
    },
    resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
    exitView: { kind: 'none', hasPassword: false }, privacy: { presets: [], blocked: [] },
    sizes: {
      maxCores: 8, minMemoryMib: 512, maxMemoryMib: 16384, comfortableMemoryMib: 8192,
      minDiskMib: 8192, comfortableDiskMib: 65536, maxDiskMib: 131072,
    },
  }
}

function sampleAppSettings(): AppSettings {
  return {
    image: null,
    oldImages: { count: 0, bytes: 0, removeOnImport: true },
    idle: {
      stop: true, stopMinutes: 30, giveBackMemory: true, browserSleep: true, browserSleepMinutes: 10,
      tabDiscard: true, tabDiscardMinutes: 15, batteryShorterIdle: true, batteryStopMinutes: 10, lowBatteryStopPercent: 0,
    },
    updateHarnesses: true,
    menuBarIcon: true,
    toolAskAlert: 'notify',
    ssh: { writeConfig: false, configPath: '~/.ssh/config', includeLine: '' },
    mcpEnabled: false,
    mcpCliPath: '/usr/bin/anclav',
    privacy: { keepDays: 7, usedMib: 0, fileMib: 5, stripUploadMetadata: false },
    about: { version: '0.3.9', build: 'test' },
  }
}

describe('Cross-platform OS adaptation', () => {
  it('adapts OpenCode and SSH manager guides for Windows, Linux, and macOS and chips tokens in GuideStepText', () => {
    const opencode = mgr('opencode', 'OpenCode')
    const orca = mgr('orca', 'Orca')
    const herdr = mgr('herdr', 'herdr')
    const superset = mgr('superset', 'Superset')

    setUa(WIN_UA)
    const winStep = appGuide(opencode, 'anclav-work', '/home/dev').steps[1]
    assert.ok(winStep.includes('Ctrl+Shift+P'), winStep)
    assert.ok(winStep.includes('%USERPROFILE%\\.ssh\\config'), winStep)
    assert.equal(winStep.includes('⌘⇧P'), false)
    assert.equal(winStep.includes('~/.ssh/config'), false)
    assert.ok(appGuide(orca, 'anclav-work', '/home/dev').steps[1].includes('%USERPROFILE%\\.ssh\\config'))
    assert.ok(appGuide(herdr, 'anclav-work', '/home/dev').steps[1].includes('%USERPROFILE%\\.ssh\\config'))
    assert.ok(appGuide(superset, 'anclav-work', '/home/dev').steps[1].includes('%USERPROFILE%\\.ssh\\config'))

    const view = renderUi(h(GuideStepText, { text: winStep, host: 'anclav-work', path: '/home/dev', onCopy: () => {} }))
    const chips = [...view.container.querySelectorAll('code.guide-chip')].map(el => el.textContent)
    assert.ok(chips.includes('Ctrl+Shift+P'))
    assert.ok(chips.includes('%USERPROFILE%\\.ssh\\config'))

    setUa(LINUX_UA)
    const linuxStep = appGuide(opencode, 'anclav-work', '/home/dev').steps[1]
    assert.ok(linuxStep.includes('Ctrl+Shift+P'), linuxStep)
    assert.ok(linuxStep.includes('~/.ssh/config'), linuxStep)
    assert.equal(linuxStep.includes('⌘⇧P'), false)

    setUa(MAC_UA)
    const macStep = appGuide(opencode, 'anclav-work', '/home/dev').steps[1]
    assert.ok(macStep.includes('⌘⇧P'), macStep)
    assert.ok(macStep.includes('~/.ssh/config'), macStep)
  })

  it('uses Super on Linux, Win on Windows, hides ⌥ as Meta off macOS, and binds Ctrl+ArrowDown in FilePreview', async () => {
    setUa(LINUX_UA)
    assert.deepEqual(shortcutParts('meta+k', false), ['Super', 'K'])

    api.terminalSettings = async () => ({
      openIn: 'page', theme: 'anclav', fontFamily: null, fontSize: 13, copyOnSelect: false,
      optionAsMeta: true, rightClick: 'menu', confirmClose: true, cursorStyle: 'block',
      cursorBlink: true, lineHeight: 120, letterSpacing: 0, fontWeight: 400, boldWeight: 700,
      scrollback: 10000, bell: 'none', greeting: true,
    })
    api.terminalFonts = async () => []
    api.onTerminalSettings = () => () => {}

    renderUi(h(TerminalSettingsSection))
    await screen.findByRole('switch', { name: 'Copy on select' })
    assert.equal(screen.queryByRole('switch', { name: '⌥ as Meta' }), null)

    setUa(WIN_UA)
    assert.deepEqual(shortcutParts('meta+k', false), ['Win', 'K'])
    let downloads = 0
    api.filesPreview = async () => ({ kind: 'text', text: 'hello', next: 5, size: 5 })
    renderUi(h(PreviewPane, { profileId: 'p1', path: '/home/dev/a.txt', onUp: () => {}, onDownload: () => { downloads += 1 } }))
    const region = screen.getByRole('region', { name: 'File' })
    fireEvent.keyDown(region, { key: 'ArrowDown', metaKey: true })
    assert.equal(downloads, 0, 'Meta+Down must not download on Windows')
    fireEvent.keyDown(region, { key: 'ArrowDown', ctrlKey: true })
    assert.equal(downloads, 1, 'Ctrl+Down must download on Windows')
  })

  it('adapts file manager wording, directory placeholders, proxy commands, and Linux system tray text', async () => {
    setUa(WIN_UA)
    assert.equal(describeCoreError('finderFailed', {}), 'File Explorer could not show it.')
    assert.ok(describeCoreError('browserUpdate', { why: 'automaticProxy' }).includes('setx ANCLAV_HOST_PROXY'))

    api.listHostDirs = async () => ({
      current: 'C:\\Users\\dev', displayCurrent: 'C:\\Users\\dev', home: 'C:\\Users\\dev',
      parent: null, isGitRepo: false, quickRoots: [], entries: [], truncated: false,
    })
    const winPicker = renderUi(h(DirectoryPicker, { open: true, externalPath: null, onSelect: () => {}, onPickFinder: () => {} }))
    assert.ok(screen.getByRole('button', { name: 'Choose in File Explorer…' }))
    assert.equal(screen.getByRole('textbox', { name: 'Folder path or filter' }).getAttribute('placeholder'), '%USERPROFILE%\\Code')
    winPicker.unmount()

    setUa(LINUX_UA)
    assert.equal(describeCoreError('finderFailed', {}), 'The file manager could not show it.')
    assert.ok(describeCoreError('browserUpdate', { why: 'automaticProxy' }).includes('export ANCLAV_HOST_PROXY='))

    const linuxGeneral = renderUi(h(GeneralSettings, { value: sampleAppSettings(), onChange: () => {} }))
    assert.ok(screen.getByRole('switch', { name: 'Show the icon in the system tray' }))
    assert.equal(screen.queryByRole('switch', { name: 'Show the icon in the menu bar' }), null)
    assert.equal(
      linuxGeneral.container.querySelector('[data-tool-ask-status="notify"]')?.textContent,
      'Shows a system notification and a badge on the system tray icon.',
    )
    linuxGeneral.unmount()

    renderUi(h(LookAndFeelStep, {
      mode: 'local',
      downloadState: { offer: null, failure: null, asking: false, download: null, ask: () => {}, start: () => {}, cancel: () => {} },
      isReady: true, importing: false,
      look: DEFAULT_APPEARANCE, onPickColors: () => {}, onPickUiSize: () => {},
      menuBarIcon: true, idleStop: true, settingsLoading: false, menuBarBusy: false, idleBusy: false,
      onToggleMenuBar: () => {}, onToggleIdleStop: () => {}, onBack: () => {}, onNext: () => {}, onSkip: () => {},
    }))
    assert.ok(screen.getByRole('switch', { name: 'System tray icon' }))
    assert.ok(screen.getByText('Show running machines and quick controls in the system tray.'))
  })

  it('skips macOS font auto-copy off macOS and uses Choose a folder… with macOS picker title', async () => {
    setUa(WIN_UA)
    const linuxView: BrowserSettingsView = {
      settings: {
        os: 'auto', width: 1440, height: 900, theme: 'dark', cores: 'auto', media: 'auto',
        languages: 'auto', timezone: 'auto', geolocation: 'auto', auto_geo: true, webrtc: 'auto',
        webgl: 'auto', fonts: 'auto', voices: 'auto', dnt: false,
        noise: { canvas: true, audio: true, text: true },
        restore_session: true, start_pages: [], ublock_enabled: true, addons: [], agent_control: false,
      },
      resolved: {
        languages: ['en-US'], timezone: 'UTC', geoLat: null, geoLon: null, webrtcIp: null,
        webgl: null, fonts: 40, cores: 4, mics: 1, cams: 0, speakers: 1, voices: 0,
      },
      choices: { screens: [[1440, 900]], webglPairs: [], fontGroups: [], machineCores: 4, mediaMax: 2 },
      fonts: null, findings: [], stale: false, browserRunning: false, machineRunning: true,
    }
    const macosView: BrowserSettingsView = {
      ...linuxView,
      settings: { ...linuxView.settings, os: { custom: 'macos' } },
      fonts: { os: 'macos', taken: false, families: 0, base: 10, baseFound: 0, missing: ['SF Pro'] },
    }
    let changes = 0
    const fontCalls: Array<[string, string]> = []
    api.browserSettings = async () => linuxView
    api.deviceChoices = async () => ({ zones: ['UTC'], locales: ['en_US.UTF-8'] })
    api.changeBrowser = async () => { changes += 1; return macosView }
    api.takeBrowserFonts = async (_id, sys, title) => {
      fontCalls.push([sys, title])
      return { noneFound: false, view: macosView }
    }

    renderUi(h(BrowserSection, { profile: sampleProfile(), onChange: () => {} }))
    await userClick(await screen.findByRole('tab', { name: 'Fingerprint' }))
    await pickOption('System', 'macOS')
    await waitFor(() => assert.equal(changes, 1))
    const pickBtn = await screen.findByRole('button', { name: 'Choose a folder…' })
    assert.equal(screen.queryByRole('button', { name: 'Take from this computer' }), null)
    assert.equal(fontCalls.length, 0, 'must not auto-copy macOS fonts on Windows')
    await userClick(pickBtn)
    await waitFor(() => assert.deepEqual(fontCalls, [['macos', 'Folder of macOS fonts']]))
  })

  it('uses OS secret store names and Windows host SSH/Claude paths across server and import views', async () => {
    setUa(WIN_UA)
    assert.deepEqual(editKeyOptions(['id_ed25519']).map(o => o.label), [
      'Keep current key', '%USERPROFILE%\\.ssh\\id_ed25519', 'New key in Windows DPAPI',
    ])

    const server: ServerView = {
      id: 'srv-1', name: 'box', host: '203.0.113.10', port: 22, user: 'deploy',
      ownKey: null, publicKey: 'ssh-ed25519 AAAA', isRoot: false, autoStart: false,
      route: { kind: 'system', hasPassword: false },
      profiles: [], usable: true, installable: false, hostKeyConfirmed: true,
      health: { state: 'checked', hop: null, reason: null, facts: null, problems: [] },
    }
    const moreView = renderUi(h(ServerMore, {
      server, hasProfiles: false, install: { busy: null, progress: null, run: () => {} }, onChange: () => {},
    }))
    await userClick(screen.getByRole('button', { name: /More/ }))
    assert.ok(screen.getByText('A key kept in Windows DPAPI; the app adds it to the server itself. Its public half:'))
    moreView.unmount()

    const discView = renderUi(h(DiscoveredServersSection, {
      hosts: [{ alias: 'prod', host: '203.0.113.10', port: 22, user: 'deploy' }],
      refreshing: false, onRefresh: () => {}, onAdd: () => {},
    }))
    assert.ok(screen.getByText('%USERPROFILE%\\.ssh\\config'))
    discView.unmount()

    api.discoverHostProviderConfigs = async () => [{
      id: 'claude:anthropic', source: 'claude', harness: 'claude-code', label: 'Anthropic',
      destination: 'provider-key', hasApiKey: true, baseUrl: null, models: [], hints: [], kind: null,
    }]
    const importView = renderUi(h(ImportHostConfigsDialog, {
      profileId: 'work', open: true, onClose: () => {}, onImported: () => {},
    }))
    await waitFor(() => assert.ok(screen.getByText('%USERPROFILE%\\.claude.json')))
    await act(async () => { importView.unmount() })

    setUa(LINUX_UA)
    assert.deepEqual(editKeyOptions(['id_ed25519']).map(o => o.label), [
      'Keep current key', '~/.ssh/id_ed25519', 'New key in Secret Service',
    ])
  })
})
