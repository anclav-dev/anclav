/* Stage 4 tests — Customize hub, the Browser work block,
   per-profile hub layout persistence, ProfileMenu spotlight jump, grouped
   saved proxies in NewProfileNetworkField, and 4-card Overview KPI strip. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor, within } from './render.ts'
import { dropProfile, followProfiles } from '../src/app/workspace-mode-store.ts'
import { ControlHub } from '../src/features/profile/ControlHub.tsx'
import { ControlHubBrowserSection } from '../src/features/profile/ControlHubBrowserSection.tsx'
import { CustomizeHubDialog } from '../src/features/profile/CustomizeHubDialog.tsx'
import { ModulesSection } from '../src/features/profile/ModulesSection.tsx'
import { ProfileMenu } from '../src/features/profile/ProfileMenu.tsx'
import type { ProfileView } from '../src/features/profile/profile-view.ts'
import type { useEndingGuard } from '../src/features/profile/useEndingGuard.tsx'
import type { useMachine } from '../src/features/profile/useMachine.ts'
import { ExitInlineDetails, ExitSelect } from '../src/features/profiles/NewProfileNetworkField.tsx'
import { api, type ProfileDetail, type SavedProxyView } from '../src/shared/api.ts'
import { onProfileBrowserPage } from '../src/shared/browser-pages.ts'
import { resetExternalAppsCacheForTests } from '../src/shared/external-apps-store.ts'
import {
  defaultHubLayout, resetHubLayoutStoreForTests, setHubBlock,
} from '../src/shared/hub-layout-store.ts'
import { clearSpotlight } from '../src/shared/lib/spotlight.ts'
import { STORAGE_KEYS, readStored, removeStored, writeStored } from '../src/shared/storage.ts'

const noop = () => {}

const saved = {
  listProjects: api.listProjects, listExternalApps: api.listExternalApps,
  harnesses: api.harnesses, listVaultEntries: api.listVaultEntries,
  exitAddress: api.exitAddress, usage: api.usage, diskUsage: api.diskUsage,
  onPorts: api.onPorts, onHarnesses: api.onHarnesses, startMachine: api.startMachine,
  checkStartResources: api.checkStartResources, nativeHostStatus: api.nativeHostStatus,
  appSettings: api.appSettings, listFolders: api.listFolders, listProfiles: api.listProfiles,
}

afterEach(() => {
  Object.assign(api, saved)
  clearSpotlight()
  resetExternalAppsCacheForTests()
  removeStored(STORAGE_KEYS.hubLayout)
  resetHubLayoutStoreForTests()
})

function makeProfile(overrides: Partial<ProfileDetail> = {}): ProfileDetail {
  return {
    id: 'hub4-dev', name: 'Dev Box', state: 'stopped', exit: 'none',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    projects: 0, browserCap: 'ready', agentsEnabled: true,
    personaEnabled: false, vaultEnabled: false, components: ['browser'],
    device: {
      hostname: 'workstation-7', user: 'dev', cpu: 'neoverse-n1',
      timezone: 'Europe/Berlin', locale: 'de_DE.UTF-8', mac: '52:54:00:11:22:33',
      machineId: '11223344556677889900aabbccddeeff', diskSerial: 'hub4disk01',
    },
    resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
    sizes: {
      maxCores: 8, minMemoryMib: 512, maxMemoryMib: 16384, comfortableMemoryMib: 12288,
      minDiskMib: 8192, comfortableDiskMib: 262144, maxDiskMib: 524288,
    },
    exitView: { kind: 'none', hasPassword: false }, exitPin: { mode: 'off' },
    sshAlias: 'anclav-hub4-dev', sshConfigEnabled: true, location: 'local',
    encrypted: false, hostBuildEnabled: false, hostBuildMode: 'off',
    stale: false, exitChanged: false, outdated: false,
    privacy: { presets: [], blocked: [] }, ports: [],
    ...overrides,
  }
}

function makeMachineStub(running: boolean): ReturnType<typeof useMachine> {
  return {
    view: {
      shown: running ? 'running' : 'stopped', action: running ? 'stop' : 'start',
      busy: false, restarting: false, canConnect: running, canBrowse: running,
    },
    act: noop, restart: noop, error: null,
  } as unknown as ReturnType<typeof useMachine>
}

function makeGuardStub(): ReturnType<typeof useEndingGuard> {
  return { stop: noop, restart: noop, dialog: null }
}

describe('Hub Stage 4: Preset defaults & per-profile hub layout store', () => {
  it('computes natural preset defaults for AI Agent, Private Browser, and Clean Linux', () => {
    const ai = makeProfile({ agentsEnabled: true, components: ['browser'], browserCap: 'ready', projects: 0 })
    assert.deepEqual(defaultHubLayout(ai), { projects: true, isolatedBrowser: false, connectedModules: true })

    const pbEmpty = makeProfile({ agentsEnabled: false, components: ['browser'], browserCap: 'ready', projects: 0 })
    assert.deepEqual(defaultHubLayout(pbEmpty), { projects: false, isolatedBrowser: true, connectedModules: true })

    const pbWithProjects = makeProfile({ agentsEnabled: false, components: ['browser'], browserCap: 'ready', projects: 2 })
    assert.deepEqual(defaultHubLayout(pbWithProjects), { projects: true, isolatedBrowser: true, connectedModules: true })

    const cleanLinux = makeProfile({ agentsEnabled: false, components: [], browserCap: 'notInstalled', projects: 0 })
    assert.deepEqual(defaultHubLayout(cleanLinux), { projects: true, isolatedBrowser: false, connectedModules: true })
  })
})

describe('Hub Stage 4: the Browser work block', () => {
  it('states the browser in plain words and handles Open, Vault, Session transfer, Identity and its settings', async () => {
    const browserOpens: string[] = []
    const unsubBrowser = onProfileBrowserPage(id => browserOpens.push(id))
    const openedViews: ProfileView[] = []
    api.nativeHostStatus = async () => ({
      cliReady: true,
      wrapperInstalled: true,
      extensionAvailable: true,
      extensionDisplayPath: '/Applications/anclav.app/Contents/Resources/extension',
      browsers: [],
      defaultFirefoxId: 'anclav@local',
      allowedIds: [],
    })

    const runningPb = makeProfile({
      id: 'pb-1',
      state: 'running',
      agentsEnabled: false,
      components: ['browser'],
      browserCap: 'ready',
      personaEnabled: true,
      vaultEnabled: true,
      browserOpen: true,
    })

    const view = renderUi(h(ControlHubBrowserSection, {
      profile: runningPb,
      running: true,
      onOpen: v => openedViews.push(v),
    }))

    const state = view.container.querySelector('[data-browser-state]')?.textContent ?? ''
    assert.equal(state, 'Running')
    assert.ok(!view.container.textContent?.includes('Ready'), 'never «Ready»')
    assert.ok(!view.container.textContent?.includes('workstation-7'), 'what sites see is told in Identity only')

    await userClick(within(view.container).getByRole('button', { name: 'Open' }))
    assert.deepEqual(browserOpens, ['pb-1'])

    await userClick(within(view.container).getByRole('button', { name: 'Vault' }))
    await userClick(within(view.container).getByRole('button', { name: 'Identity' }))
    await userClick(within(view.container).getByRole('button', { name: 'Browser settings' }))
    assert.deepEqual(openedViews, ['vault', 'device', 'browser'])

    await userClick(within(view.container).getByRole('button', { name: 'Session transfer' }))
    assert.ok(await screen.findByText('Transfer account'))
    view.unmount()

    // A machine that is off: «Start» in place of «Open».
    const starts: string[] = []
    const stoppedPb = makeProfile({ id: 'pb-stopped', state: 'stopped', agentsEnabled: false, components: ['browser'], browserCap: 'ready' })
    const stoppedView = renderUi(h(ControlHubBrowserSection, {
      profile: stoppedPb,
      running: false,
      onOpen: noop,
      onStart: () => starts.push('start'),
    }))
    assert.equal(within(stoppedView.container).queryByRole('button', { name: 'Vault' }), null)
    assert.equal(within(stoppedView.container).queryByRole('button', { name: 'Identity' }), null)
    assert.equal(stoppedView.container.querySelector('[data-browser-state]')?.textContent, 'The machine is off')
    assert.equal(within(stoppedView.container).queryByRole('button', { name: 'Open' }), null)
    await userClick(within(stoppedView.container).getByRole('button', { name: 'Start' }))
    assert.deepEqual(starts, ['start'])
    stoppedView.unmount()

    // Missing browser layer or not-installed browser acts in 1 click without dumping into settings.
    openedViews.length = 0
    const origSetBrowser = api.setBrowserInstalled
    const origAppSettings = api.appSettings
    const origFindLocal = api.findLocalImage
    const origImageDownload = api.imageDownload
    const installedIds: string[] = []
    let startedImageDownload = 0
    api.setBrowserInstalled = async (id: string) => {
      installedIds.push(id)
      return makeProfile({ id, components: ['browser'], browserCap: 'ready' })
    }
    api.appSettings = async () => ({
      ...(await origAppSettings()),
      image: { id: 'img-old', kernel: 'Linux 6.12', built: '2025-01-01', sizeMib: 512, outdated: true, hasBrowser: true },
    })
    api.findLocalImage = async () => null
    api.imageDownload = async () => { startedImageDownload += 1 }
    try {
      const notInstalled = makeProfile({ id: 'pb-notinst', components: [], browserCap: 'notInstalled' })
      const notInstView = renderUi(h(ControlHubBrowserSection, {
        profile: notInstalled,
        running: false,
        onOpen: v => openedViews.push(v),
      }))
      await userClick(within(notInstView.container).getByRole('button', { name: 'Install browser' }))
      await waitFor(() => assert.deepEqual(installedIds, ['pb-notinst']))
      assert.deepEqual(openedViews, [], '1-click install must not navigate away to settings')
      notInstView.unmount()

      const noLayer = makeProfile({ id: 'pb-nolayer', components: ['browser'], browserCap: 'noLayer' })
      const noLayerView = renderUi(h(ControlHubBrowserSection, {
        profile: noLayer,
        running: false,
        onOpen: v => openedViews.push(v),
      }))
      assert.ok(noLayerView.container.textContent?.includes('Needs Browser component'))
      await userClick(within(noLayerView.container).getByRole('button', { name: 'Install browser' }))
      await waitFor(() => assert.equal(startedImageDownload, 1))
      assert.deepEqual(openedViews, [], 'noLayer 1-click must start runtime download inline, not open browser settings')
      noLayerView.unmount()
    } finally {
      api.setBrowserInstalled = origSetBrowser
      api.appSettings = origAppSettings
      api.findLocalImage = origFindLocal
      api.imageDownload = origImageDownload
    }
    unsubBrowser()
  })
})

describe('Hub Stage 4: Customize hub dialog, live ControlHub effect, Reset, delete cleanup & ProfileMenu', () => {
  it('toggles hub blocks live on ControlHub from CustomizeHubDialog, persists to storage, resets to default, and cleans up on dropProfile', async () => {
    api.listProjects = async () => []
    api.listExternalApps = async () => []
    api.harnesses = async () => ({ harnesses: [], providers: [], endpoints: [], claudeCode: null, variables: [] })
    api.listVaultEntries = async () => []
    api.onPorts = () => noop
    api.onHarnesses = () => noop

    const profile = makeProfile({ id: 'hub4-live', state: 'running', ports: [] })
    const view = renderUi(h('div', null,
      h(ControlHub, {
        profile,
        machine: makeMachineStub(true),
        guard: makeGuardStub(),
        onChange: noop,
        onOpen: noop,
        onOpenNetwork: noop,
        onRestart: noop,
      }),
      h(CustomizeHubDialog, { open: true, profile, onOpenChange: noop }),
    ))

    const hub = view.container.querySelector('[data-control-hub]') as HTMLElement
    assert.equal(within(hub).queryByRole('button', { name: /Customize hub/ }), null, 'ControlHub stays free of Customize hub clutter')
    assert.equal(hub.querySelector('[data-quick-editors]'), null, 'Quick editors removed from ControlHub')
    const customizer = document.querySelector('[data-customize-hub]') as HTMLElement
    assert.ok(customizer, 'CustomizeHubDialog mounts switches inside dialog')
    assert.ok(hub.querySelector('[data-control-hub-work]'), 'AI Agent shows Projects by default')
    assert.equal(hub.querySelector('[data-control-hub-browser]'), null, 'AI Agent hides Isolated Browser by default')
    assert.equal(hub.querySelector('[data-status-block="ports"]'), null, 'Ports never appears in ControlHubStatusGrid')
    assert.equal(within(customizer).queryAllByRole('switch').length, 3, '3 crisp switches in Customize hub')
    assert.equal(within(customizer).queryByRole('switch', { name: 'Quick editors' }), null, 'no Quick editors toggle')
    assert.equal(within(customizer).queryByRole('switch', { name: 'Ports' }), null, 'no Ports toggle in Customize hub')

    const resetBtn = screen.getByRole('button', { name: 'Reset to default' }) as HTMLButtonElement
    assert.equal(resetBtn.disabled, true, 'Reset disabled when at preset defaults')

    // Enable Isolated Browser; disable Projects.
    await userClick(within(customizer).getByRole('switch', { name: 'Browser' }))
    await userClick(within(customizer).getByRole('switch', { name: 'Projects' }))

    assert.ok(hub.querySelector('[data-control-hub-browser]'), 'Isolated Browser appears live')
    assert.equal(hub.querySelector('[data-control-hub-work]'), null, 'Projects hidden live')
    assert.equal(resetBtn.disabled, false)
    assert.ok(readStored(STORAGE_KEYS.hubLayout)?.includes('hub4-live'))
    view.unmount()

    // Reset to default clears overrides for hub4-live.
    const resetView = renderUi(h(CustomizeHubDialog, { open: true, profile, onOpenChange: noop }))
    await userClick(screen.getByRole('button', { name: 'Reset to default' }))
    assert.equal((screen.getByRole('button', { name: 'Reset to default' }) as HTMLButtonElement).disabled, true)
    assert.equal((readStored(STORAGE_KEYS.hubLayout) ?? '').includes('hub4-live'), false)
    resetView.unmount()

    // Deleting via dropProfile or CLI/Overview (followProfiles -> pruneHubLayouts) wipes stale entries,
    // and legacy quickEditors + prototype-pollution keys (__proto__, constructor, prototype) are ignored safely.
    setHubBlock('gone-profile', 'isolatedBrowser', true)
    setHubBlock('cli-deleted', 'projects', false)
    setHubBlock('kept-profile', 'connectedModules', false)
    setHubBlock('__proto__', 'isolatedBrowser', true)
    dropProfile('gone-profile')
    followProfiles(new Set(['kept-profile']))
    const storedAfterPrune = readStored(STORAGE_KEYS.hubLayout) ?? ''
    assert.equal(storedAfterPrune.includes('gone-profile'), false)
    assert.equal(storedAfterPrune.includes('cli-deleted'), false)
    assert.ok(storedAfterPrune.includes('kept-profile'))

    writeStored(
      STORAGE_KEYS.hubLayout,
      '{"__proto__":{"isolatedBrowser":true},"constructor":{"projects":false},"legacy-p":{"quickEditors":false}}',
    )
    resetHubLayoutStoreForTests()
    const legacyView = renderUi(h(CustomizeHubDialog, { open: true, profile: makeProfile({ id: 'legacy-p' }), onOpenChange: noop }))
    assert.equal(
      (screen.getByRole('button', { name: 'Reset to default' }) as HTMLButtonElement).disabled,
      true,
      'legacy quickEditors entries are gracefully ignored',
    )
    legacyView.unmount()
    const protoView = renderUi(h(CustomizeHubDialog, { open: true, profile: makeProfile({ id: 'constructor' }), onOpenChange: noop }))
    assert.equal(
      (screen.getByRole('button', { name: 'Reset to default' }) as HTMLButtonElement).disabled,
      true,
      'prototype-key entries never leak into resolved overrides',
    )
    protoView.unmount()
  })

  it('keeps ModulesSection free of Customize hub and opens CustomizeHubDialog live from ProfileMenu', async () => {
    api.listFolders = async () => []
    api.listProfiles = async () => []
    api.listProjects = async () => []
    api.listExternalApps = async () => []
    api.harnesses = async () => ({ harnesses: [], providers: [], endpoints: [], claudeCode: null, variables: [] })
    api.listVaultEntries = async () => []
    api.onPorts = () => noop
    api.onHarnesses = () => noop
    const profile = makeProfile({ id: 'hub4-menu', state: 'running' })

    const modView = renderUi(h(ModulesSection, { profile, onChange: noop, onResources: noop }))
    assert.equal(modView.container.querySelector('[data-customize-hub]'), null, 'ModulesSection renders only VM capability modules')
    assert.equal(modView.container.querySelector('[data-spotlight-target="profile:customize-hub"]'), null)
    modView.unmount()

    let customizeCallbacks = 0
    const view = renderUi(h('div', null,
      h(ProfileMenu, {
        profile,
        canConnect: true,
        onCustomizeHub: () => { customizeCallbacks += 1 },
        onDeleted: noop,
      }),
      h(ControlHub, {
        profile,
        machine: makeMachineStub(true),
        guard: makeGuardStub(),
        onChange: noop,
        onOpen: noop,
        onOpenNetwork: noop,
        onRestart: noop,
      }),
    ))
    await userClick(within(view.container).getByRole('button', { name: /More for Dev Box/ }))
    const customizeItem = await screen.findByRole('menuitem', { name: 'Customize hub…' })
    await userClick(customizeItem)
    assert.equal(customizeCallbacks, 1)

    const customizer = await waitFor(() => {
      const el = document.querySelector('[data-customize-hub]') as HTMLElement | null
      assert.ok(el)
      return el
    })
    const hub = view.container.querySelector('[data-control-hub]') as HTMLElement
    assert.equal(hub.querySelector('[data-control-hub-browser]'), null)
    await userClick(within(customizer).getByRole('switch', { name: 'Browser' }))
    assert.ok(hub.querySelector('[data-control-hub-browser]'), 'dialog switch updates ControlHub live')
    await userClick(screen.getByRole('button', { name: 'Done' }))
    await waitFor(() => assert.equal(document.querySelector('[data-customize-hub]'), null))
    view.unmount()
  })

  it('keeps ExitSelect concise (5 modes) and renders saved proxies in ExitInlineDetails with VisibleText and truncating endpoint', async () => {
    const proxies: SavedProxyView[] = [{
      id: 'px-1', name: 'Frankfurt\u202EResidential', kind: 'socks5',
      endpoint: '203.0.113.10:1080', hasPassword: true, names: 'proxy',
      profileCount: 0, profiles: [],
    }]
    renderUi(h('div', null,
      h(ExitSelect, { value: 'new-proxy', proxies, onChange: noop, onClearError: noop }),
      h(ExitInlineDetails, {
        value: 'new-proxy',
        proxies,
        proxyLine: '',
        onProxyLine: noop,
        proxyError: '',
        onProxyError: noop,
        pickedWg: null,
        onPickedWg: noop,
        onChange: noop,
        onProxyAdded: noop,
      }),
    ))
    const trigger = screen.getByRole('combobox', { name: 'Network' })
    await act(async () => {
      fireEvent.pointerDown(trigger, { pointerType: 'mouse', button: 0 })
      fireEvent.mouseDown(trigger, { button: 0 })
      fireEvent.click(trigger)
    })
    assert.equal(screen.getAllByRole('option').length, 6, 'ExitSelect stays concise with only 6 core modes')

    const proxyTrigger = screen.getByRole('combobox', { name: 'Proxy' })
    await act(async () => { fireEvent.pointerDown(proxyTrigger, { pointerType: 'mouse', button: 0 }); fireEvent.mouseDown(proxyTrigger, { button: 0 }); fireEvent.click(proxyTrigger) })
    const row = await screen.findByRole('option', { name: /Frankfurt/ })
    assert.ok(row.textContent?.includes('203.0.113.10:1080'))
    assert.ok(row.querySelector('[data-slot="hidden-char"]'), 'untrusted proxy name is wrapped in VisibleText')
  })
})
