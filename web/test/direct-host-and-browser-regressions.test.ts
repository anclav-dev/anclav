/* Regression tests for direct-host, remote KVM, and browser fixes:
   - BrowserSection skips auto takeBrowserFonts('macos') on direct_host & remote KVM profiles
   - ConnectEditorDialog resolves real remote home on direct_host (running & stopped)
   - BrowserSection restart confirmation survives BrowserNotInstalled unmount and skips direct_host
   - Direct VPS parity: ports view access, ProfileTopBar exit label, ResourcesSection UseRow, NewProfileDialog */
import { strict as assert } from 'node:assert'
import { useState } from 'react'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, userPress, waitFor } from './render.ts'
import {
  restoreNewProfileApi, sampleServer, SETTINGS_WITH_BROWSER, setupNewProfileDefaults,
} from './new-profile-fixtures.ts'
import { isAccessibleSettingsView } from '../src/app/profile-configure.ts'
import { ProfileTopBar } from '../src/app/ProfileTopBar.tsx'
import { BrowserSection } from '../src/features/profile/BrowserSection.tsx'
import { ConnectEditorDialog } from '../src/features/profile/ConnectEditorDialog.tsx'
import { ModulesSection } from '../src/features/profile/ModulesSection.tsx'
import { ProjectsSection } from '../src/features/profile/ProjectsSection.tsx'
import { ResourcesSection } from '../src/features/profile/ResourcesSection.tsx'
import { settingsSections } from '../src/features/profile/settings-sections.ts'
import { NewProfileDialog } from '../src/features/profiles/NewProfileDialog.tsx'
import {
  api, type BrowserChange, type BrowserSettingsView, type ProfileDetail, type ServerView,
} from '../src/shared/api.ts'

const saved = {
  browserSettings: api.browserSettings,
  changeBrowser: api.changeBrowser,
  takeBrowserFonts: api.takeBrowserFonts,
  deviceChoices: api.deviceChoices,
  setBrowserInstalled: api.setBrowserInstalled,
  filesHome: api.filesHome,
  listServers: api.listServers,
  listProjects: api.listProjects,
  listExternalApps: api.listExternalApps,
  exitAddress: api.exitAddress,
  saveTemplate: api.saveTemplate,
  appSettings: api.appSettings,
}

afterEach(() => {
  Object.assign(api, saved)
  restoreNewProfileApi()
})

const SAMPLE_BROWSER_VIEW: BrowserSettingsView = {
  settings: {
    width: 1920, height: 1080, os: 'auto', languages: 'auto', timezone: 'auto', geolocation: 'auto',
    auto_geo: true, webrtc: 'auto', noise: { canvas: true, audio: true, text: true },
    webgl: 'auto', fonts: 'auto', cores: 'auto', media: 'auto', voices: 'auto',
    dnt: false, start_pages: [], restore_session: true, theme: 'dark', ublock_enabled: false, addons: [],
    agent_control: false,
  },
  resolved: {
    languages: ['en-US', 'en'], timezone: 'UTC', cores: 4, fonts: 80, mics: 1, cams: 0, speakers: 1,
    webgl: null, voices: 0, webrtcIp: null, geoLat: null, geoLon: null,
  },
  findings: [],
  stale: false,
  machineRunning: true,
  choices: { screens: [[1920, 1080]], fontGroups: ['latin'], webglPairs: [], machineCores: 4, mediaMax: 2 },
  fonts: { os: 'macos', taken: false, missing: ['San Francisco'] },
}

function sampleProfile(overrides: Partial<ProfileDetail> = {}): ProfileDetail {
  return {
    id: 'p-1',
    name: 'Direct Box',
    state: 'running',
    exit: 'system',
    hardware: { cpu: 'x86_64', cores: 4, memoryMib: 8192 },
    projects: 0,
    browserCap: 'ready',
    personaEnabled: true,
    agentsEnabled: true,
    location: 'local',
    runtimeMode: 'micro_vm',
    sshAlias: 'anclav-p-1',
    sshConfigEnabled: true,
    encrypted: false,
    hostBuildEnabled: false,
    hostBuildMode: 'off',
    exitView: { kind: 'system', hasPassword: false },
    exitPin: { mode: 'off' },
    components: ['browser'],
    stale: false,
    exitChanged: false,
    outdated: false,
    resources: { cores: 4, memoryMib: 8192, diskMib: 65536 },
    device: {
      hostname: 'vm-rand',
      user: 'randuser',
      cpu: 'neoverse-n1',
      timezone: 'UTC',
      locale: 'en_US.UTF-8',
      mac: '52:54:00:01:02:03',
      machineId: '0123456789abcdef0123456789abcdef',
      diskSerial: 'disk001',
    },
    privacy: { presets: [], blocked: [] },
    sizes: {
      maxCores: 8, minMemoryMib: 512, maxMemoryMib: 16384, comfortableMemoryMib: 8192,
      minDiskMib: 8192, comfortableDiskMib: 65536, maxDiskMib: 131072,
    },
    ...overrides,
  }
}

async function selectComboOption(label: string, optionName: string) {
  const trigger = await screen.findByRole('combobox', { name: label })
  await act(async () => {
    fireEvent.pointerDown(trigger, { pointerType: 'mouse', button: 0 })
    fireEvent.mouseDown(trigger, { button: 0 })
    fireEvent.click(trigger)
  })
  const option = await screen.findByRole('option', { name: optionName })
  await userPress(option)
}

describe('Direct-host, remote KVM, and browser regression fixes', () => {
  it('does not call api.takeBrowserFonts when switching Browser OS to macOS on direct_host or remote KVM profiles', async () => {
    const changes: BrowserChange[] = []
    let fontCalls = 0
    api.browserSettings = async () => SAMPLE_BROWSER_VIEW
    api.deviceChoices = async () => ({ zones: ['UTC'], locales: ['en_US.UTF-8'] })
    api.changeBrowser = async (_id, change) => {
      changes.push(change)
      return {
        ...SAMPLE_BROWSER_VIEW,
        settings: { ...SAMPLE_BROWSER_VIEW.settings, os: { custom: 'macos' } },
        fonts: { os: 'macos', taken: false, missing: ['San Francisco'] },
      }
    }
    api.takeBrowserFonts = async () => {
      fontCalls += 1
      throw new Error('onServer font error')
    }

    for (const profile of [
      sampleProfile({ id: 'direct-1', location: 'server', runtimeMode: 'direct_host', personaEnabled: true }),
      sampleProfile({ id: 'kvm-1', location: 'server', runtimeMode: 'micro_vm', personaEnabled: true }),
    ]) {
      const view = renderUi(h(BrowserSection, { profile, onChange: () => {} }))
      await userClick(await screen.findByRole('tab', { name: 'Fingerprint' }))
      await selectComboOption('System', 'macOS')
      await waitFor(() => assert.ok(changes.some(c => c.setting === 'os' && c.value !== 'auto' && c.value.custom === 'macos')))
      assert.equal(fontCalls, 0, `${profile.id} must not call takeBrowserFonts`)
      assert.equal(screen.queryByRole('button', { name: 'Take from this computer' }), null)
      view.unmount()
      changes.length = 0
    }
  })

  it('resolves real remote home path on direct_host in ConnectEditorDialog (running via filesHome, stopped via listServers)', async () => {
    api.listProjects = async () => []
    api.listExternalApps = async () => []
    api.filesHome = async () => '/home/ubuntu'
    const servers: ServerView[] = [{
      ...sampleServer('srv-vps', 'Hetzner VPS', false),
      user: 'deploy',
      profiles: ['Direct Box'],
      supportsMicroVm: false,
      supportsDirectHost: true,
    }]
    api.listServers = async () => servers

    const runningDirect = sampleProfile({
      id: 'direct-run',
      state: 'running',
      location: 'server',
      runtimeMode: 'direct_host',
      serverName: 'Hetzner VPS',
    })
    const first = renderUi(h(ConnectEditorDialog, { profile: runningDirect, open: true, onClose: () => {} }))
    await waitFor(() => assert.ok(screen.getByText('/home/ubuntu')))
    assert.equal(screen.queryByText('/home/randuser'), null)
    first.unmount()

    const stoppedDirect = sampleProfile({
      id: 'direct-stop',
      state: 'stopped',
      location: 'server',
      runtimeMode: 'direct_host',
      serverName: 'Hetzner VPS',
    })
    renderUi(h(ConnectEditorDialog, { profile: stoppedDirect, open: true, onClose: () => {} }))
    await waitFor(() => assert.ok(screen.getByText('/home/deploy')))
    assert.equal(screen.queryByText('/home/randuser'), null)
  })

  it('keeps BrowserSection restart confirmation mounted across BrowserNotInstalled unmount and skips it on direct_host', async () => {
    api.browserSettings = async () => SAMPLE_BROWSER_VIEW
    api.deviceChoices = async () => ({ zones: ['UTC'], locales: ['en_US.UTF-8'] })

    api.setBrowserInstalled = async (_id, on) => sampleProfile({
      id: 'local-run',
      state: 'running',
      location: 'local',
      runtimeMode: 'micro_vm',
      components: on ? ['browser'] : [],
      browserCap: on ? 'needsRestart' : 'notInstalled',
    })

    function LocalHarness() {
      const [profile, setProfile] = useState(() => sampleProfile({
        id: 'local-run',
        state: 'running',
        location: 'local',
        runtimeMode: 'micro_vm',
        components: [],
        browserCap: 'notInstalled',
      }))
      return h(BrowserSection, { profile, onChange: setProfile })
    }

    const localView = renderUi(h(LocalHarness))
    await userClick(screen.getByRole('button', { name: 'Install browser' }))
    await waitFor(() => assert.ok(screen.getByText('Restart the machine now?')))
    await userClick(screen.getByRole('button', { name: 'Later' }))
    localView.unmount()

    // Direct VPS immediately gets browserCap: 'ready' — must never show restart dialog in BrowserSection or ModulesSection.
    api.setBrowserInstalled = async (_id, on) => sampleProfile({
      id: 'vps-run',
      state: 'running',
      location: 'server',
      runtimeMode: 'direct_host',
      components: on ? ['browser'] : [],
      browserCap: on ? 'ready' : 'notInstalled',
    })

    function DirectModulesHarness() {
      const [profile, setProfile] = useState(() => sampleProfile({
        id: 'vps-run',
        state: 'running',
        location: 'server',
        runtimeMode: 'direct_host',
        components: [],
        browserCap: 'notInstalled',
      }))
      return h(ModulesSection, { profile, onChange: setProfile, onResources: () => {}, module: 'browser' })
    }

    renderUi(h(DirectModulesHarness))
    await userClick(screen.getByRole('button', { name: 'Install browser' }))
    await waitFor(() => assert.ok(screen.getByRole('tab', { name: 'General & Data' })))
    assert.equal(screen.queryByText('Restart the machine now?'), null)
  })

  it('supports Direct VPS ports access, ProfileTopBar fallback label, and hides UseRow on remote KVM ResourcesSection', async () => {
    const direct = sampleProfile({ location: 'server', runtimeMode: 'direct_host', serverName: 'hetzner-eu' })
    const remoteKvm = sampleProfile({ location: 'server', runtimeMode: 'micro_vm', serverName: 'kvm-eu' })
    assert.equal(isAccessibleSettingsView('ports', direct), true)
    assert.equal(isAccessibleSettingsView('ports', remoteKvm), false)

    api.exitAddress = async () => null
    const topBar = renderUi(h(ProfileTopBar, { profileId: direct.id, profile: direct }))
    assert.ok(screen.getByText('hetzner-eu'))
    assert.equal(screen.queryByText('This computer'), null)
    topBar.unmount()

    const noNameDirect = sampleProfile({ location: 'server', runtimeMode: 'direct_host', serverName: undefined })
    const topBarFallback = renderUi(h(ProfileTopBar, { profileId: noNameDirect.id, profile: noNameDirect }))
    assert.ok(screen.getByText('Direct VPS'))
    assert.equal(screen.queryByText('This computer'), null)
    topBarFallback.unmount()

    renderUi(h(ResourcesSection, { profile: remoteKvm, onChange: () => {} }))
    assert.equal(screen.queryByText('Uses now'), null)
  })

  it('unlocks Computer bridge in settings and ProjectsSection for KVM server and Direct VPS profiles', async () => {
    api.listProjects = async () => []
    const direct = sampleProfile({
      id: 'direct-cb',
      state: 'stopped',
      location: 'server',
      runtimeMode: 'direct_host',
      serverName: 'hetzner-eu',
      agentsEnabled: true,
    })
    const remoteKvm = sampleProfile({
      id: 'kvm-cb',
      state: 'stopped',
      location: 'server',
      runtimeMode: 'micro_vm',
      serverName: 'kvm-eu',
      agentsEnabled: true,
    })
    const directBrowserOnly = sampleProfile({
      id: 'direct-pb',
      state: 'stopped',
      location: 'server',
      runtimeMode: 'direct_host',
      agentsEnabled: false,
      components: ['browser'],
      browserCap: 'ready',
      projects: 0,
      hostBuildEnabled: false,
      hostBuildMode: 'off',
    })

    for (const profile of [direct, remoteKvm]) {
      assert.equal(isAccessibleSettingsView('host-build', profile), true, `${profile.id} allows host-build view`)
      assert.equal(settingsSections(profile).some(s => s.id === 'host-build'), true, `${profile.id} includes host-build in settingsSections`)

      const view = renderUi(h(ProjectsSection, {
        profileId: profile.id,
        running: false,
        profile,
        onTerminal: () => {},
        onProfileChange: () => {},
      }))
      await waitFor(() => assert.ok(screen.getByRole('button', { name: /Computer bridge/ })))
      view.unmount()
    }

    assert.equal(isAccessibleSettingsView('host-build', directBrowserOnly), false)
    assert.equal(settingsSections(directBrowserOnly).some(s => s.id === 'host-build'), false)
  })

  it('keeps Direct VPS modules toggleable even without local guest image and sanitizes saveTemplate', async () => {
    setupNewProfileDefaults()
    const directServer: ServerView = {
      ...sampleServer('srv-direct', 'Hetzner Direct', false),
      supportsMicroVm: false,
      supportsDirectHost: true,
    }
    api.listServers = async () => [directServer]
    api.appSettings = async () => ({ ...SETTINGS_WITH_BROWSER, image: null })
    let savedInput: Parameters<typeof api.saveTemplate>[0] | null = null
    api.saveTemplate = async input => {
      savedInput = input
      return {
        id: 'tpl-direct',
        name: input.name,
        serverId: input.serverId ?? undefined,
        encrypted: input.encrypted,
        exitKind: input.exitKind,
        savedProxyId: input.savedProxyId ?? undefined,
        resources: input.resources,
        browserEnabled: input.browserEnabled,
        browserOs: input.browserOs ?? undefined,
        browserMatchDevice: input.browserMatchDevice,
        personaEnabled: input.personaEnabled,
        agentsEnabled: input.agentsEnabled,
        vaultEnabled: input.vaultEnabled,
      }
    }

    await act(async () => {
      renderUi(h(NewProfileDialog, { open: true, onOpenChange: () => {}, onCreated: () => {} }))
    })
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Customize modules' })))
    assert.equal(screen.queryByRole('button', { name: 'Customize' }), null, 'HardwareRow is hidden in Direct VPS mode')

    await userClick(screen.getByRole('button', { name: 'Customize modules' }))
    assert.equal(screen.getByRole('switch', { name: 'AI Agents' }).getAttribute('aria-checked'), 'true')
    assert.equal(screen.getByRole('switch', { name: 'Browser' }).getAttribute('aria-checked'), 'true')
    assert.equal(screen.getByRole('switch', { name: 'Browser' }).getAttribute('aria-disabled'), null)
    assert.equal(screen.queryByRole('switch', { name: 'Device' }), null)
    assert.ok(screen.getByRole('switch', { name: 'Vault' }))

    await userClick(screen.getByRole('button', { name: 'Templates' }))
    await userClick(await screen.findByRole('menuitem', { name: 'Save template' }))
    fireEvent.change(screen.getByRole('textbox', { name: 'Template name' }), { target: { value: 'Direct Tpl' } })
    await userClick(screen.getByRole('button', { name: 'Save' }))
    await waitFor(() => assert.ok(savedInput !== null))
    assert.equal(savedInput!.exitKind, 'system')
    assert.equal(savedInput!.personaEnabled, false)
    assert.equal(savedInput!.browserEnabled, true)
    assert.equal(savedInput!.encrypted, false)
  })
})
