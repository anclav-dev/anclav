/* Wave 2A one-click core UX tests: Create & Start, NoImageScreen, Browser,
   Restart now CTAs, ExitDown, ReadyCheckRow, ConnectEditorDialog, FIFO queue,
   ProjectRow, HarnessAccess/Card, and disambiguated Light weight. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'
import { useState } from 'react'

import { act, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { pickOption, restoreNewProfileApi, setupNewProfileDefaults } from './new-profile-fixtures.ts'
import { NoImageScreen } from '../src/app/NoImageScreen.tsx'
import { BrowserSection } from '../src/features/profile/BrowserSection.tsx'
import { ConnectEditorDialog } from '../src/features/profile/ConnectEditorDialog.tsx'
import { ExitSection } from '../src/features/profile/ExitSection.tsx'
import { HarnessAccess } from '../src/features/profile/HarnessAccess.tsx'
import { HostBuildSection } from '../src/features/profile/HostBuildSection.tsx'
import { JournalSection } from '../src/features/profile/JournalSection.tsx'
import { OverviewSection } from '../src/features/profile/OverviewSection.tsx'
import { ProfileHeader } from '../src/features/profile/ProfileHeader.tsx'
import { ProjectRow } from '../src/features/profile/ProjectRow.tsx'
import { ProvidersSection } from '../src/features/profile/ProvidersSection.tsx'
import { ReadyCheckRow } from '../src/features/profile/ReadyCheckRow.tsx'
import { NewProfileDialog } from '../src/features/profiles/NewProfileDialog.tsx'
import type { CreatedProfileMeta } from '../src/features/profiles/new-profile-submit.ts'
import {
  api, type BrowserSettingsView, type ConnectExternalResult, type ExternalAppView,
  type HarnessRow, type HarnessesView, type ProfileDetail, type ProfileSummary, type ProjectView,
  type ReadyCheckView, type SavedProxyView,
} from '../src/shared/api.ts'
import { onProfileBrowserPage } from '../src/shared/browser-pages.ts'
import { setLangForTests, t } from '../src/shared/i18n/index.ts'
import { es } from '../src/shared/i18n/es.ts'
import { ja } from '../src/shared/i18n/ja.ts'
import { ko } from '../src/shared/i18n/ko.ts'
import { ru } from '../src/shared/i18n/ru.ts'
import { zh } from '../src/shared/i18n/zh.ts'
import { consumeSpotlight, peekSpotlight } from '../src/shared/lib/spotlight.ts'

const saved = { ...api }

afterEach(() => {
  restoreNewProfileApi()
  Object.assign(api, saved)
  setLangForTests('en')
  consumeSpotlight('profile:exit')
})

function sampleProfile(overrides: Partial<ProfileDetail> = {}): ProfileDetail {
  return {
    id: 'w2a', name: 'Wave2A', state: 'running', exit: 'socks5',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    projects: 1, browserCap: 'ready', sshAlias: 'anclav-w2a', sshConfigEnabled: true,
    location: 'local', encrypted: false, hostBuildEnabled: false, hostBuildMode: 'off',
    agentsEnabled: true, personaEnabled: true, exitPin: { mode: 'off' }, components: ['browser'],
    stale: false, exitChanged: false, outdated: false,
    device: {
      hostname: 'debian-w2a', user: 'dev', cpu: 'neoverse-n1', timezone: 'UTC', locale: 'en_US.UTF-8',
      mac: '52:54:00:01:02:03', machineId: '0123456789abcdef0123456789abcdef', diskSerial: 'disk001',
    },
    resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
    exitView: { kind: 'socks5', endpoint: 'proxy.example:1080', hasPassword: false },
    privacy: { presets: [], blocked: [] },
    sizes: {
      maxCores: 8, minMemoryMib: 512, maxMemoryMib: 16384, comfortableMemoryMib: 8192,
      minDiskMib: 8192, comfortableDiskMib: 65536, maxDiskMib: 131072,
    },
    ...overrides,
  }
}

describe('Wave 2A — Create & Start, NoImageScreen, and Browser automation', () => {
  it('routes Create & Start per preset and skips start on Create stopped', async () => {
    setupNewProfileDefaults()
    const started: string[] = []
    const browsed: string[] = []
    const stopBrowse = onProfileBrowserPage(id => browsed.push(id))
    api.startMachine = async id => { started.push(id) }
    api.matchBrowserDevice = async () => ({} as Awaited<ReturnType<typeof api.matchBrowserDevice>>)
    let seq = 0
    api.createProfile = async (name, _d, resources, exit, _s, _f, _e, personaEnabled, agentsEnabled) => ({
      id: `p-${++seq}`, name, state: 'stopped', exit, projects: 0, browserCap: 'notInstalled',
      personaEnabled, agentsEnabled,
      hardware: { cpu: 'Neoverse-N1', cores: resources.cores, memoryMib: resources.memoryMib },
    }) as ProfileSummary

    try {
      let lastMeta: CreatedProfileMeta | undefined
      // 1) AI Agent + Create & Start → starts machine & navigates to providers.
      const v1 = renderUi(h(NewProfileDialog, {
        open: true, onOpenChange: () => {}, onCreated: (_id, meta) => { lastMeta = meta },
      }))
      assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))
      await userClick(screen.getByRole('button', { name: 'Create & Start' }))
      await waitFor(() => assert.equal(lastMeta?.profile.id, 'p-1'))
      assert.equal(lastMeta?.view, 'providers')
      await waitFor(() => assert.deepEqual(started, ['p-1']))
      assert.deepEqual(browsed, [])
      v1.unmount()

      // 2) Private Browser + Create & Start → opens isolated browser, overview, no direct startMachine.
      const v2 = renderUi(h(NewProfileDialog, {
        open: true, onOpenChange: () => {}, onCreated: (_id, meta) => { lastMeta = meta },
      }))
      assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))
      await userClick(screen.getByRole('button', { name: 'Private Browser' }))
      await userClick(screen.getByRole('button', { name: 'Create & Start' }))
      await waitFor(() => assert.equal(lastMeta?.profile.id, 'p-2'))
      assert.equal(lastMeta?.view, 'overview')
      assert.deepEqual(browsed, ['p-2'])
      assert.deepEqual(started, ['p-1'])
      v2.unmount()

      // 3) Clean Linux + Create stopped → does not start, routes to overview.
      const v3 = renderUi(h(NewProfileDialog, {
        open: true, onOpenChange: () => {}, onCreated: (_id, meta) => { lastMeta = meta },
      }))
      assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))
      await userClick(screen.getByRole('button', { name: 'Clean Linux' }))
      await userClick(screen.getByRole('button', { name: 'Create' }))
      await waitFor(() => assert.equal(lastMeta?.profile.id, 'p-3'))
      assert.equal(lastMeta?.start, false)
      assert.equal(lastMeta?.view, 'overview')
      assert.deepEqual(started, ['p-1'])
      v3.unmount()
    } finally {
      stopBrowse()
    }
  })

  it('shows Create first profile on NoImageScreen when ready with zero profiles', async () => {
    api.imageOffer = async () => ({ current: 'img-1', state: 'upToDate', image: 'img-1', bytes: null, download: null })
    api.findLocalImage = async () => null
    api.onImageDownload = () => () => {}
    let openedNew = 0
    renderUi(h(NoImageScreen, {
      onDone: () => {}, onLater: () => {}, initialSshConfig: false, hasProfiles: false,
      onCreateFirstProfile: () => { openedNew += 1 },
    }))
    await userClick(await screen.findByRole('button', { name: 'Create first profile' }))
    assert.equal(openedNew, 1)
  })

  it('auto-pulls macOS fonts on OS=macos and restarts browser from stale banner', async () => {
    const baseView: BrowserSettingsView = {
      settings: {
        width: 1440, height: 900, os: 'auto', languages: 'auto', timezone: 'auto', geolocation: 'auto',
        auto_geo: true, webrtc: 'auto', noise: { canvas: true, audio: true, text: true }, webgl: 'auto',
        fonts: 'auto', cores: 'auto', media: 'auto', voices: 'auto', dnt: false, start_pages: [],
        restore_session: true, theme: 'dark', ublock_enabled: false, addons: [],
      },
      resolved: {
        os: 'linux', languages: ['en-US'], timezone: 'UTC', geoLat: null, geoLon: null, webrtcIp: null,
        webgl: null, fonts: 40, cores: 4, mics: 1, cams: 0, speakers: 1, voices: 0,
      },
      choices: { screens: [[1440, 900]], webglPairs: [], fontGroups: [], machineCores: 4 },
      fonts: null, findings: [], stale: true, browserRunning: true, machineRunning: true,
    }
    const macosView: BrowserSettingsView = {
      ...baseView,
      settings: { ...baseView.settings, os: { custom: 'macos' } },
      fonts: { os: 'macos', taken: false, families: 0, base: 10, baseFound: 0, missing: ['SF Pro'] },
    }
    const calls: string[] = []
    api.browserSettings = async () => baseView
    api.deviceChoices = async () => ({ zones: ['UTC'], locales: ['en_US.UTF-8'] })
    api.changeBrowser = async () => { calls.push('changeBrowser'); return macosView }
    api.takeBrowserFonts = async (_id, sys) => {
      calls.push(`takeFonts:${sys}`)
      return { noneFound: false, view: { ...macosView, fonts: { ...macosView.fonts!, taken: true, missing: [] } } }
    }
    api.browserRestart = async () => { calls.push('browserRestart') }
    const origUa = Object.getOwnPropertyDescriptor(navigator, 'userAgent')
    Object.defineProperty(navigator, 'userAgent', { value: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)', configurable: true })

    try {
      renderUi(h(BrowserSection, { profile: sampleProfile(), onChange: () => {} }))
      const restartBtn = await screen.findByRole('button', { name: 'Restart browser' })
      await userClick(restartBtn)
      await waitFor(() => assert.ok(calls.includes('browserRestart')))

      await userClick(screen.getByRole('tab', { name: 'Fingerprint' }))
      await pickOption('System', 'macOS')
      await waitFor(() => assert.ok(calls.includes('takeFonts:macos')))
    } finally {
      if (origUa) Object.defineProperty(navigator, 'userAgent', origUa)
      else delete (navigator as { userAgent?: string }).userAgent
    }
  })
})

describe('Wave 2A — Live Restart now CTAs, ExitDown recovery & ReadyCheckRow Open Network', () => {
  it('renders live Restart now in ProfileHeader, JournalSection and OverviewSection and ExitDown actions, and asks in ExitSection and HostBuildSection', async () => {
    const proxies: SavedProxyView[] = [{
      id: 'px-eu', name: 'EU Residential', kind: 'socks5', endpoint: 'eu.example:1080',
      hasPassword: false, names: 'proxy', profileCount: 0, profiles: [],
    }]
    let checks = 0
    let boundProxy = ''
    let restarts = 0
    api.checkExit = async () => { checks += 1 }
    api.listProxies = async () => proxies
    api.onProxyCheck = () => () => {}
    api.bindSavedProxy = async (_pid, pxId) => {
      boundProxy = pxId
      return sampleProfile({ exitChanged: true })
    }
    api.restartMachine = async () => { restarts += 1 }

    const p = sampleProfile({ stale: true, exitDown: 'proxyUnreachable', exitChanged: true })
    const hView = renderUi(h(ProfileHeader, {
      profile: p, onChange: () => {}, onTerminal: () => {}, onBrowser: () => {}, onNetwork: () => {}, onDeleted: () => {},
    }))
    await userClick(await screen.findByRole('button', { name: 'Retry check' }))
    await waitFor(() => assert.ok(checks >= 2))
    await userClick(await screen.findByRole('button', { name: 'Switch proxy & restart' }))
    await userClick(await screen.findByRole('menuitem', { name: 'EU Residential' }))
    await waitFor(() => assert.equal(boundProxy, 'px-eu'))
    assert.ok(restarts >= 1)
    assert.ok(screen.getByRole('button', { name: 'Restart now' }))
    hView.unmount()

    let sectionRestarts = 0
    const onRestart = () => { sectionRestarts += 1 }
    api.setExit = async () => sampleProfile({ state: 'running', exit: 'system', exitView: { kind: 'system', hasPassword: false }, exitChanged: false })
    let setExitProfile: (next: ProfileDetail) => void = () => {}
    const eView = renderUi(h(function ExitHarness() {
      const [prof, setProf] = useState(() => sampleProfile({ exitChanged: false }))
      setExitProfile = setProf
      return h(ExitSection, { profile: prof, onChange: setProf, onRestart })
    }))
    // A running machine is asked first («Restart the machine?»), then restarts itself.
    await pickOption('Exit', 'This computer')
    await userClick(await screen.findByRole('button', { name: 'Restart' }))
    await waitFor(() => assert.equal(sectionRestarts, 1))
    await act(async () => { setExitProfile(sampleProfile({ state: 'stopped', exitChanged: false })) })
    await act(async () => { setExitProfile(sampleProfile({ state: 'running', exitChanged: false })) })
    assert.equal(screen.queryByRole('button', { name: 'Restart now' }), null)
    eView.unmount()
    api.journalRows = async () => ({ settings: { on: true, keep: false }, tunnel: false, running: true, reading: false, rows: [] })
    const jView = renderUi(h(JournalSection, { profileId: 'w2a', running: true, onRestart }))
    await userClick(await screen.findByRole('button', { name: 'Restart now' }))
    jView.unmount()
    // A mode change asks before a restart in the section itself (host-build.test.ts):
    // no «Restart now» note there.
    api.setHostBuildMode = async (_id, mode) => sampleProfile({ hostBuildMode: mode, state: 'running' })
    const hbView = renderUi(h(function HbHarness() {
      const [prof, setProf] = useState(() => sampleProfile({ hostBuildMode: 'full', state: 'running' }))
      return h(HostBuildSection, { profile: prof, onChange: setProf })
    }))
    await userClick(screen.getByRole('button', { name: 'Off' }))
    await waitFor(() => assert.equal(screen.getByRole('button', { name: 'Off' }).getAttribute('aria-pressed'), 'true'))
    assert.equal(screen.queryByRole('button', { name: 'Restart now' }), null)
    hbView.unmount()
    api.exitAddress = async () => ({ ip: '1.2.3.4', country: 'DE' })
    api.blockedSince = async () => ({ total: 0, byHost: [] })
    api.onConnections = () => () => {}
    api.harnesses = async () => ({ harnesses: [], providers: [], endpoints: [], variables: [] })
    api.harnessAccounts = async () => ({ stopped: false, accounts: [], unreadable: [] })
    api.onHarnesses = () => () => {}
    api.listProjects = async () => []
    api.onProjects = () => () => {}
    const oView = renderUi(h(OverviewSection, { profile: p, onRestart }))
    await userClick(screen.getByRole('button', { name: 'Restart now' }))
    assert.equal(sectionRestarts, 3)
    oView.unmount()
  })

  it('shows Open Network in ReadyCheckRow on network failure and sets spotlight', async () => {
    const failedReport: ReadyCheckView = {
      status: 'warn', isolation: { state: 'ok', leaks: 0, checks: 12 },
      network: { state: 'exitDown', reachable: 0, total: 0, why: 'proxyUnreachable' },
      elapsedMs: 120, at: 1_700_000_000,
    }
    api.profileReadyCheck = async () => failedReport
    let netClicks = 0
    renderUi(h(ReadyCheckRow, { profile: sampleProfile(), running: true, onNetwork: () => { netClicks += 1 } }))
    await userClick(screen.getByRole('button', { name: 'Check' }))
    await userClick(await screen.findByRole('button', { name: 'Open Network' }))
    assert.equal(netClicks, 1)
    assert.equal(peekSpotlight(), 'profile:exit')
  })
})

describe('Wave 2A — 1-Click IDE, FIFO Agent Queue, ProjectRow, HarnessAccess & i18n', () => {
  it('queues multiple agent installs FIFO, shows Queued, omits duplicate Connect, and shows Network on blocked host', async () => {
    const hA: HarnessRow = {
      id: 'claude-code', title: 'Claude Code', version: '2.0.0', installed: null, outdated: false,
      providers: ['anthropic'], signsIn: false, login: 'claude login', tellsSignIn: true, updateFailed: null, permissionMode: 'ask',
    }
    const hB: HarnessRow = {
      id: 'codex', title: 'Codex CLI', version: '1.0.0', installed: null, outdated: false,
      providers: ['openai'], signsIn: false, login: 'codex login', tellsSignIn: true, updateFailed: null, permissionMode: 'ask',
    }
    let cur: HarnessesView = { harnesses: [hA, hB], providers: [], endpoints: [], claudeCode: null, variables: [] }
    const resolvers: Array<() => void> = []
    const order: string[] = []
    api.harnesses = async () => cur
    api.harnessAccounts = async () => ({ stopped: false, accounts: [], unreadable: [] })
    api.onHarnesses = () => () => {}
    api.listExternalApps = async () => []
    api.listProjects = async () => []
    api.exitReach = async () => ({
      state: 'checked',
      hosts: [{ host: 'api.anthropic.com', port: 443, outcome: 'refused', harnesses: ['claude-code'], endpoints: [] }],
    })
    api.changeHarness = (_id, harnessId) => new Promise<HarnessesView>(resolve => {
      order.push(harnessId)
      resolvers.push(() => {
        cur = { ...cur, harnesses: cur.harnesses.map(x => (x.id === harnessId ? { ...x, installed: x.version } : x)) }
        resolve(cur)
      })
    })

    let netClicks = 0
    renderUi(h(ProvidersSection, {
      profile: sampleProfile(), onChange: () => {}, onNetwork: () => { netClicks += 1 }, onSignIn: () => {},
    }))
    const installBtns = await screen.findAllByRole('button', { name: 'Install' })
    assert.equal(installBtns.length, 2)
    await userClick(installBtns[0]!)
    assert.deepEqual(order, ['claude-code'])
    // Second agent's Install button remains clickable while first installs!
    assert.equal((installBtns[1] as HTMLButtonElement).disabled, false)
    await userClick(installBtns[1]!)
    assert.ok(await screen.findAllByText('Queued'))
    assert.deepEqual(order, ['claude-code'], 'second waits in FIFO queue until head finishes')

    await act(async () => { resolvers[0]!() })
    await waitFor(() => assert.deepEqual(order, ['claude-code', 'codex']))
    await act(async () => { resolvers[1]!() })
    await waitFor(() => assert.equal(screen.queryByText('Queued'), null))

    // Blocked host inline Network button works directly on HarnessCard.
    await userClick(await screen.findByRole('button', { name: 'Network' }))
    assert.equal(netClicks, 1)

    // Duplicate Connect button is no longer shown inside AI Agents header.
    assert.equal(screen.queryByRole('button', { name: 'Connect' }), null)
  })

  it('shows Open in… directly on stopped ProjectRow, Enable browser & restart in HarnessAccess, and translates Light weight', async () => {
    const proj: ProjectView = {
      name: 'demo', hostPath: '/Users/you/demo', guestPath: '/home/dev/work/demo', ignore: [],
      state: 'off', pending: 0, files: 0, conflicts: [], conflictCount: 0, heldBack: [], heldBackCount: 0,
      guestKept: [], guestKeptCount: 0, toReview: [], toReviewCount: 0, notSynced: 0, putBack: 0,
    }
    let connected = ''
    const rView = renderUi(h(ProjectRow, {
      project: proj, running: false,
      actions: {
        onConnect: p => { connected = p.name }, onReveal: () => {}, onTerminal: () => {}, onRemove: () => {},
        onFiles: async () => ({ conflicts: [], heldBack: [], guestKept: [], toReview: [] }), onReview: () => {},
      },
    }))
    assert.equal(screen.queryByRole('button', { name: 'Terminal' }), null)
    await userClick(screen.getByRole('button', { name: 'Open in…' }))
    assert.equal(connected, 'demo')
    rView.unmount()

    const apps: ExternalAppView[] = [{ id: 'cursor', title: 'Cursor', kind: 'editor', installed: true, directRemote: true }]
    const launched: string[] = []
    api.listExternalApps = async () => apps
    api.listProjects = async () => [proj]
    api.connectExternalApp = async (_pid, appId) => {
      launched.push(appId)
      return { sshAlias: 'anclav-w2a', guestPath: proj.guestPath, sshEnabled: true, launched: true, directRemote: true } as ConnectExternalResult
    }
    const cView = renderUi(h(ConnectEditorDialog, { profile: sampleProfile(), open: true, onClose: () => {} }))
    await userClick(await screen.findByRole('button', { name: 'How to use Cursor' }))
    assert.ok(await screen.findByRole('button', { name: 'Open Cursor' }))
    assert.deepEqual(launched, [])
    await userClick(screen.getByRole('button', { name: 'Back to apps' }))
    await userClick(screen.getByRole('button', { name: /^Cursor/ }))
    await waitFor(() => assert.deepEqual(launched, ['cursor']))
    cView.unmount()

    let installedBrowser = false
    let restarted = 0
    api.setBrowserInstalled = async (_id, on) => { installedBrowser = on; return sampleProfile({ state: 'running' }) }
    const codex: HarnessRow = {
      id: 'codex', title: 'Codex CLI', version: '1.0.0', installed: '1.0.0', outdated: false,
      providers: ['openai'], signsIn: true, login: 'codex login', tellsSignIn: true, updateFailed: null, permissionMode: 'ask',
    }
    renderUi(h(HarnessAccess, {
      h: codex, work: { busy: null, failed: () => undefined, harness: () => {}, key: () => {}, preset: () => {}, change: () => {} },
      profileId: 'w2a', accounts: [], onAccounts: () => {}, onSignIn: () => {}, browserCap: 'notInstalled', onRestart: () => { restarted += 1 },
    }))
    await userClick(screen.getByRole('button', { name: 'Enable browser & restart' }))
    await waitFor(() => assert.equal(installedBrowser, true))
    assert.equal(restarted, 1)

    assert.equal(t('Light', undefined, 'weight'), 'Light')
    setLangForTests('ru', ru); assert.equal(t('Light', undefined, 'weight'), 'Светлый')
    setLangForTests('zh', zh); assert.equal(t('Light', undefined, 'weight'), '细体')
    setLangForTests('ja', ja); assert.equal(t('Light', undefined, 'weight'), 'ライト')
    setLangForTests('ko', ko); assert.equal(t('Light', undefined, 'weight'), '얇게')
    setLangForTests('es', es); assert.equal(t('Light', undefined, 'weight'), 'Ligera')
  })
})
