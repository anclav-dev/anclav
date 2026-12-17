/* Jump & Spotlight (`shared/lib/spotlight.ts`, `shared/ui/spotlight.tsx`):
   - one-shot request/consume semantics and TTL expiry;
   - `<StrictMode>` lifecycle safety (scroll fires and timer clears active state);
   - re-trigger replay (clears `data-spotlight` before re-applying) and `target` reset;
   - ProvidersSection «Connect» button + OverviewSection ConnectRow spotlight;
   - SettingsPage async-deferred spotlight for browser-extension, guest-image,
     secret-store, and servers. */
import { strict as assert } from 'node:assert'
import { readFileSync } from 'node:fs'
import { afterEach, describe, it, mock } from 'node:test'
import { StrictMode, useState } from 'react'

import { act, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { OverviewSection } from '../src/features/profile/OverviewSection.tsx'
import { ProvidersSection } from '../src/features/profile/ProvidersSection.tsx'
import { SettingsPage } from '../src/features/settings/components/SettingsPage.tsx'
import { api, type AppSettings, type NativeHostStatus, type ProfileDetail, type SecretStoreView, type ServerView } from '../src/shared/api.ts'
import {
  SPOTLIGHT_DURATION_MS,
  SPOTLIGHT_TTL_MS,
  clearSpotlight,
  consumeSpotlight,
  peekSpotlight,
  requestSpotlight,
  subscribeSpotlight,
} from '../src/shared/lib/spotlight.ts'
import { Spotlight } from '../src/shared/ui/spotlight.tsx'

const saved = {
  appSettings: api.appSettings,
  harnesses: api.harnesses,
  harnessAccounts: api.harnessAccounts,
  exitReach: api.exitReach,
  onHarnesses: api.onHarnesses,
  nativeHostStatus: api.nativeHostStatus,
  secretStore: api.secretStore,
  listServers: api.listServers,
  discoverSshServers: api.discoverSshServers,
  findLocalImage: api.findLocalImage,
  scrollIntoView: HTMLElement.prototype.scrollIntoView,
  scrollTo: HTMLElement.prototype.scrollTo,
  requestAnimationFrame: globalThis.requestAnimationFrame,
  cancelAnimationFrame: globalThis.cancelAnimationFrame,
}

afterEach(() => {
  clearSpotlight()
  mock.timers.reset()
  api.appSettings = saved.appSettings
  api.harnesses = saved.harnesses
  api.harnessAccounts = saved.harnessAccounts
  api.exitReach = saved.exitReach
  api.onHarnesses = saved.onHarnesses
  api.nativeHostStatus = saved.nativeHostStatus
  api.secretStore = saved.secretStore
  api.listServers = saved.listServers
  api.discoverSshServers = saved.discoverSshServers
  api.findLocalImage = saved.findLocalImage
  HTMLElement.prototype.scrollIntoView = saved.scrollIntoView
  HTMLElement.prototype.scrollTo = saved.scrollTo
  globalThis.requestAnimationFrame = saved.requestAnimationFrame
  globalThis.cancelAnimationFrame = saved.cancelAnimationFrame
  delete document.documentElement.dataset.motion
  window.location.hash = ''
})

function sampleProfile(): ProfileDetail {
  return {
    id: 'work',
    name: 'Work',
    state: 'stopped',
    exit: 'none',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    projects: 0,
    browserCap: 'notInstalled',
    sshAlias: 'anclav-work',
    sshConfigEnabled: false,
    location: 'local',
    encrypted: false,
    hostBuildEnabled: false,
    hostBuildMode: 'off',
    exitPin: { mode: 'off' },
    components: [],
    stale: false,
    exitChanged: false,
    outdated: false,
    device: {
      hostname: 'debian-1a2b',
      user: 'dev',
      cpu: 'neoverse-n1',
      timezone: 'UTC',
      locale: 'en_US.UTF-8',
      mac: '52:54:00:01:02:03',
      machineId: '0123456789abcdef0123456789abcdef',
      diskSerial: 'disk001',
    },
    resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
    exitView: { kind: 'none', hasPassword: false },
    privacy: { presets: [], blocked: [] },
    sizes: {
      maxCores: 8,
      minMemoryMib: 512,
      maxMemoryMib: 16384,
      comfortableMemoryMib: 8192,
      minDiskMib: 8192,
      comfortableDiskMib: 65536,
      maxDiskMib: 131072,
    },
  }
}

function sampleSettings(): AppSettings {
  return {
    menuBarIcon: true,
    idle: { minutes: 30, memoryMib: 0 },
    updateHarnesses: false,
    image: { id: '2026.12', version: '1.0.0', built: '2026-12-01', sizeMib: 512, kernel: '6.12', outdated: false, hasBrowser: true },
    oldImages: [],
    ssh: { writeConfig: false, configPath: '~/.ssh/config', includeLine: 'Include ~/.anclav/ssh_config' },
    privacy: { keepDays: 7, fileMib: 8, usedMib: 0, stripUploadMetadata: false },
    about: { version: '0.1.0', build: 'test' },
  } as AppSettings
}

function installMockFrames() {
  mock.timers.enable({ apis: ['setTimeout'] })
  globalThis.requestAnimationFrame = cb => Number(setTimeout(() => cb(0), 16))
  globalThis.cancelAnimationFrame = id => clearTimeout(id)
}

describe('spotlight store', () => {
  it('claims pending targets once, ignores mismatches, and enforces the TTL', () => {
    const start = 10_000
    let notifications = 0
    const stop = subscribeSpotlight(() => { notifications += 1 })
    try {
      const seq1 = requestSpotlight('profile:connect', start)
      assert.equal(notifications, 1)
      assert.equal(peekSpotlight(start + 100), 'profile:connect')
      assert.equal(consumeSpotlight('profile:exit', start + 100), null)
      assert.equal(peekSpotlight(start + 100), 'profile:connect')

      assert.equal(consumeSpotlight('profile:connect', start + 200), seq1)
      assert.equal(consumeSpotlight('profile:connect', start + 200), null)
      assert.equal(peekSpotlight(start + 200), null)

      const seq2 = requestSpotlight('settings:guest-image', start + 1000)
      assert.ok(seq2 > seq1)
      assert.equal(peekSpotlight(start + 1000 + SPOTLIGHT_TTL_MS), null)
      assert.equal(consumeSpotlight('settings:guest-image', start + 1000 + SPOTLIGHT_TTL_MS), null)
    } finally {
      stop()
    }
  })

  it('uses neutral gray tokens in CSS without any orange brand accent', () => {
    const tokensCss = readFileSync(new URL('../src/styles/design-tokens.css', import.meta.url), 'utf8')
    const spotlightBlock = tokensCss.slice(tokensCss.indexOf('@keyframes spotlight-pulse'))
    assert.match(spotlightBlock, /--foreground/)
    assert.match(spotlightBlock, /--ring-tab/)
    assert.doesNotMatch(spotlightBlock, /--brand-accent|--primary|--info|orange/i)
  })
})

describe('Spotlight component', () => {
  it('survives StrictMode double-effect mount: scrolls once, highlights, and clears after duration', () => {
    installMockFrames()
    const scrollCalls: ScrollIntoViewOptions[] = []
    HTMLElement.prototype.scrollIntoView = function (arg?: boolean | ScrollIntoViewOptions) {
      if (arg && typeof arg === 'object') scrollCalls.push(arg)
    }

    requestSpotlight('profile:exit')
    const { container } = renderUi(
      h(StrictMode, null, h(Spotlight, { target: 'profile:exit' }, h('div', null, 'Exit card'))),
    )

    const node = container.querySelector('[data-spotlight-target="profile:exit"]')
    assert.ok(node)
    assert.equal(node.getAttribute('data-spotlight'), 'active')
    act(() => { mock.timers.tick(20) })
    assert.equal(scrollCalls.length, 1)
    assert.deepEqual(scrollCalls[0], { behavior: 'smooth', block: 'center' })

    act(() => { mock.timers.tick(SPOTLIGHT_DURATION_MS) })
    assert.equal(node.getAttribute('data-spotlight'), null)
  })

  it('replays cleanly when re-triggered while active and resets when target changes', async () => {
    installMockFrames()
    const scrollCalls: ScrollIntoViewOptions[] = []
    HTMLElement.prototype.scrollIntoView = function (arg?: boolean | ScrollIntoViewOptions) {
      if (arg && typeof arg === 'object') scrollCalls.push(arg)
    }

    function Harness() {
      const [target, setTarget] = useState<'profile:resources' | 'profile:exit'>('profile:resources')
      return h('div', null,
        h('button', { type: 'button', onClick: () => setTarget('profile:exit') }, 'swap'),
        h(Spotlight, { target }, h('div', null, 'Card')),
      )
    }

    requestSpotlight('profile:resources')
    const { container } = renderUi(h(Harness))
    const node = container.querySelector('[data-spotlight-target="profile:resources"]')
    assert.ok(node)
    assert.equal(node.getAttribute('data-spotlight'), 'active')
    act(() => { mock.timers.tick(20) })
    assert.equal(scrollCalls.length, 1)

    act(() => { mock.timers.tick(800) })
    act(() => { requestSpotlight('profile:resources') })
    // Toggled off during the two-frame gap so WKWebView restarts CSS keyframes cleanly.
    assert.equal(node.getAttribute('data-spotlight'), null)

    act(() => { mock.timers.tick(20) })
    act(() => { mock.timers.tick(20) })
    assert.equal(node.getAttribute('data-spotlight'), 'active')
    assert.equal(scrollCalls.length, 2)

    // Original timer would have expired by now; re-trigger extended it cleanly.
    act(() => { mock.timers.tick(1000) })
    assert.equal(node.getAttribute('data-spotlight'), 'active')

    await userClick(screen.getByRole('button', { name: 'swap' }))
    assert.equal(node.getAttribute('data-spotlight-target'), 'profile:exit')
    assert.equal(node.getAttribute('data-spotlight'), null)
  })

  it('uses auto scroll behavior under reduced motion and waits until ready=true', async () => {
    document.documentElement.dataset.motion = 'reduce'
    const scrollCalls: ScrollIntoViewOptions[] = []
    HTMLElement.prototype.scrollIntoView = function (arg?: boolean | ScrollIntoViewOptions) {
      if (arg && typeof arg === 'object') scrollCalls.push(arg)
    }

    function Deferred() {
      const [ready, setReady] = useState(false)
      return h('div', null,
        h('button', { type: 'button', onClick: () => setReady(true) }, 'ready'),
        h(Spotlight, { target: 'profile:providers', ready }, h('div', null, 'Providers')),
      )
    }

    requestSpotlight('profile:providers')
    const { container } = renderUi(h(Deferred))
    const node = container.querySelector('[data-spotlight-target="profile:providers"]')
    assert.ok(node)
    assert.equal(node.getAttribute('data-spotlight'), null)
    assert.equal(peekSpotlight(), 'profile:providers')

    await userClick(screen.getByRole('button', { name: 'ready' }))
    assert.equal(node.getAttribute('data-spotlight'), 'active')
    await waitFor(() => assert.equal(scrollCalls.length, 1))
    assert.deepEqual(scrollCalls[0], { behavior: 'auto', block: 'center' })
  })
})

describe('ProvidersSection direct Connect & Overview ConnectRow spotlight', () => {
  it('opens ConnectEditorDialog directly from ProvidersSection Connect and highlights ConnectRow on spotlight', async () => {
    const profile = sampleProfile()
    const origListApps = api.listExternalApps
    const origListProjects = api.listProjects
    api.harnesses = () => Promise.resolve({ harnesses: [], providers: [], endpoints: [], variables: [] })
    api.harnessAccounts = () => Promise.resolve({ stopped: false, accounts: [], unreadable: [] })
    api.exitReach = () => Promise.resolve({ state: 'none' })
    api.onHarnesses = () => () => {}
    api.listExternalApps = () => Promise.resolve([])
    api.listProjects = () => Promise.resolve([])

    const scrollCalls: ScrollIntoViewOptions[] = []
    HTMLElement.prototype.scrollIntoView = function (arg?: boolean | ScrollIntoViewOptions) {
      if (arg && typeof arg === 'object') scrollCalls.push(arg)
    }

    try {
      const providers = renderUi(h(ProvidersSection, { profile, onChange: () => {}, onNetwork: () => {}, onSignIn: () => {} }))
      await userClick(screen.getByRole('button', { name: 'Connect' }))
      assert.ok(await screen.findByText('Connect external app'))
      providers.unmount()

      requestSpotlight('profile:connect')
      assert.equal(peekSpotlight(), 'profile:connect')
      const overview = renderUi(h(OverviewSection, { profile }))
      const row = overview.container.querySelector('[data-spotlight-target="profile:connect"]')
      assert.ok(row)
      assert.equal(row.getAttribute('data-spotlight-variant'), 'row')
      assert.equal(row.getAttribute('data-spotlight'), 'active')
      await waitFor(() => assert.equal(scrollCalls.length, 1))
    } finally {
      api.listExternalApps = origListApps
      api.listProjects = origListProjects
    }
  })
})

describe('SettingsPage cross-section spotlight jumps', () => {
  it('defers settings:browser-extension until both appSettings and nativeHostStatus resolve', async () => {
    window.location.hash = '#settings/integrations'
    let resolveSettings: ((value: AppSettings) => void) | null = null
    let resolveHost: ((value: NativeHostStatus) => void) | null = null
    api.appSettings = () => new Promise<AppSettings>(resolve => { resolveSettings = resolve })
    api.nativeHostStatus = () => new Promise<NativeHostStatus>(resolve => { resolveHost = resolve })

    let scrollToTopCalls = 0
    HTMLElement.prototype.scrollTo = () => { scrollToTopCalls += 1 }
    const scrollCalls: ScrollIntoViewOptions[] = []
    HTMLElement.prototype.scrollIntoView = function (arg?: boolean | ScrollIntoViewOptions) {
      if (arg && typeof arg === 'object') scrollCalls.push(arg)
    }

    requestSpotlight('settings:browser-extension')
    const { container } = renderUi(h(SettingsPage))
    assert.equal(scrollToTopCalls, 0)
    assert.equal(container.querySelector('[data-spotlight-target="settings:browser-extension"]'), null)

    await act(async () => {
      resolveHost?.({
        cliReady: true,
        extensionAvailable: true,
        extensionDisplayPath: '/app/extension',
        browsers: [],
      })
    })
    // ExtensionCard is mounted, but appSettings above it has not resolved yet — spotlight waits.
    const deferred = container.querySelector('[data-spotlight-target="settings:browser-extension"]')
    assert.ok(deferred)
    assert.equal(deferred.getAttribute('data-spotlight'), null)
    assert.equal(peekSpotlight(), 'settings:browser-extension')

    await act(async () => { resolveSettings?.(sampleSettings()) })
    assert.equal(deferred.getAttribute('data-spotlight'), 'active')
    await waitFor(() => assert.equal(scrollCalls.length, 1))
  })

  it('catches settings:guest-image after async appSettings resolves on #settings/machines', async () => {
    window.location.hash = '#settings/machines'
    let resolveSettings: ((value: AppSettings) => void) | null = null
    api.appSettings = () => new Promise<AppSettings>(resolve => { resolveSettings = resolve })
    api.findLocalImage = async () => null

    const scrollCalls: ScrollIntoViewOptions[] = []
    HTMLElement.prototype.scrollIntoView = function (arg?: boolean | ScrollIntoViewOptions) {
      if (arg && typeof arg === 'object') scrollCalls.push(arg)
    }

    requestSpotlight('settings:guest-image')
    const { container } = renderUi(h(SettingsPage))
    assert.equal(container.querySelector('[data-spotlight-target="settings:guest-image"]'), null)

    await act(async () => { resolveSettings?.(sampleSettings()) })
    const target = container.querySelector('[data-spotlight-target="settings:guest-image"]')
    assert.ok(target)
    assert.equal(target.getAttribute('data-spotlight'), 'active')
    await waitFor(() => assert.equal(scrollCalls.length, 1))
  })

  it('highlights Secret storage and Servers once their cards load', async () => {
    window.location.hash = '#settings/secrets'
    let resolveStore: ((value: SecretStoreView) => void) | null = null
    api.appSettings = async () => sampleSettings()
    api.secretStore = () => new Promise<SecretStoreView>(resolve => { resolveStore = resolve })

    const scrollCalls: ScrollIntoViewOptions[] = []
    HTMLElement.prototype.scrollIntoView = function (arg?: boolean | ScrollIntoViewOptions) {
      if (arg && typeof arg === 'object') scrollCalls.push(arg)
    }

    requestSpotlight('settings:secret-store')
    const secrets = renderUi(h(SettingsPage))
    assert.equal(secrets.container.querySelector('[data-spotlight-target="settings:secret-store"]'), null)
    await act(async () => {
      resolveStore?.({ chosen: { kind: 'keychain' }, stores: [{ kind: 'keychain', version: null, state: 'ready' }] })
    })
    const secretTarget = secrets.container.querySelector('[data-spotlight-target="settings:secret-store"]')
    assert.ok(secretTarget)
    assert.equal(secretTarget.getAttribute('data-spotlight'), 'active')
    await waitFor(() => assert.equal(scrollCalls.length, 1))
    secrets.unmount()

    window.location.hash = '#settings/servers'
    let resolveServers: ((value: ServerView[]) => void) | null = null
    api.listServers = () => new Promise<ServerView[]>(resolve => { resolveServers = resolve })
    api.discoverSshServers = async () => []

    requestSpotlight('settings:servers')
    const servers = renderUi(h(SettingsPage))
    assert.equal(servers.container.querySelector('[data-spotlight-target="settings:servers"]'), null)
    await act(async () => { resolveServers?.([]) })
    const serverTarget = servers.container.querySelector('[data-spotlight-target="settings:servers"]')
    assert.ok(serverTarget)
    assert.equal(serverTarget.getAttribute('data-spotlight'), 'active')
    await waitFor(() => assert.equal(scrollCalls.length, 2))
  })
})
