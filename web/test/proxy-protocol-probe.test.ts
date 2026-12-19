/* Proxy protocol auto-detect & selector (`Auto | SOCKS5 | HTTP`):
   - Explicit `http://` / `socks5://` scheme always wins with zero probe calls
   - `Auto` probes SOCKS5 vs HTTP strictly via `api.probeProxyProtocol(line, profileId)`
   - `unreachable` prompts to pick SOCKS5 or HTTP (never silently defaults to SOCKS5)
   - `entryDown` fails closed with `whyWords(why)` and never saves
   - `NewProfileDialog` direct submit resolves protocol before `createProfile`
   - `ProxyLibrarySection` exposes `+ Add proxy` reusing `NewProxyLine`. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, userPress, waitFor } from './render.ts'
import { ExitSection } from '../src/features/profile/ExitSection.tsx'
import { NewProfileDialog } from '../src/features/profiles/NewProfileDialog.tsx'
import { NetworkStepError, submitNewProfile } from '../src/features/profiles/new-profile-submit.ts'
import { ProxyLibrarySection } from '../src/features/settings/components/ProxyLibrarySection.tsx'
import {
  api, type AppSettings, type DrawnDevice, type ExitInput, type ProfileDetail,
  type ProfileSummary, type SaveProxyInput, type SavedProxyView,
} from '../src/shared/api.ts'
import { NewProxyLine } from '../src/shared/proxy-pick.tsx'

const originalApi = {
  parseProxyLine: api.parseProxyLine,
  probeProxyProtocol: api.probeProxyProtocol,
  saveProxy: api.saveProxy,
  listProxies: api.listProxies,
  onProxyCheck: api.onProxyCheck,
  checkProxies: api.checkProxies,
  bindSavedProxy: api.bindSavedProxy,
  createProfile: api.createProfile,
  setExit: api.setExit,
  drawDevice: api.drawDevice,
  listServers: api.listServers,
  listTemplates: api.listTemplates,
  cpuModels: api.cpuModels,
  appSettings: api.appSettings,
  listProfiles: api.listProfiles,
  listFolders: api.listFolders,
  setBrowserInstalled: api.setBrowserInstalled,
  startMachine: api.startMachine,
  checkStartResources: api.checkStartResources,
}

afterEach(() => { Object.assign(api, originalApi) })

const DRAWN: DrawnDevice = {
  device: { hostname: 'debian-1a2b', user: 'sam' },
  resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
  view: {
    hostname: 'debian-1a2b', user: 'sam', cpu: 'neoverse-n1', timezone: 'UTC', locale: 'en_US.UTF-8',
    mac: '52:54:00:3a:91:7e', machineId: '6f1d2a9c3b7e4f0a8c5d1e2f3a4b5c6d', diskSerial: 'a3f9c2d17e5b40c8961f',
  },
  hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
  sizes: {
    maxCores: 10, minMemoryMib: 512, maxMemoryMib: 16384, comfortableMemoryMib: 12288,
    minDiskMib: 8192, comfortableDiskMib: 262144, maxDiskMib: 524288,
    recommended: { cores: 4, memoryMib: 4096, diskMib: 131072 },
  },
  maxCores: 10, maxMemoryMib: 16384,
}

const APP_SETTINGS: AppSettings = {
  image: { id: 'debian-13', kernel: 'Linux 6.12', built: '2026-12-12', sizeMib: 2048, outdated: false, hasBrowser: true },
  oldImages: { count: 0, bytes: 0, removeOnImport: true },
  idle: { stop: true, stopMinutes: 30, giveBackMemory: true, browserSleep: true, browserSleepMinutes: 10, tabDiscard: true, tabDiscardMinutes: 15, batteryShorterIdle: true, batteryStopMinutes: 10, lowBatteryStopPercent: 0 },
  updateHarnesses: true, menuBarIcon: true, toolAskAlert: 'notify',
  ssh: { writeConfig: false, configPath: '~/.ssh/config', includeLine: '' },
  privacy: { keepDays: 7, usedMib: 0, fileMib: 5, stripUploadMetadata: false },
  about: { version: '0.3.8', build: 'test' },
}

function makeSaved(input: SaveProxyInput, id = 'px-saved'): SavedProxyView {
  return {
    id, kind: input.kind, endpoint: input.endpoint, user: input.user,
    hasPassword: Boolean(input.password), names: 'proxy', profileCount: 0, profiles: [],
  }
}

function profileWith(id: string, exitView: ProfileDetail['exitView']): ProfileDetail {
  return {
    id, name: 'Test', state: 'stopped', location: 'local', exit: exitView.kind, exitView,
    exitPin: { mode: 'off' }, hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    resources: { cores: 4, memoryMib: 4096, diskMib: 20480 }, stale: false, outdated: false, exitChanged: false,
    components: [], browserCap: 'ready', projects: 0, encrypted: false,
  } as unknown as ProfileDetail
}

async function pickOption(label: string, optionName: string) {
  const trigger = screen.getByRole('combobox', { name: label })
  await act(async () => {
    fireEvent.pointerDown(trigger, { pointerType: 'mouse', button: 0 })
    fireEvent.mouseDown(trigger, { button: 0 })
    fireEvent.click(trigger)
  })
  await userPress(await screen.findByRole('option', { name: optionName }))
}

describe('NewProxyLine protocol selector and auto-detect', () => {
  it('always honors explicit scheme without calling probeProxyProtocol', async () => {
    let probeCalls = 0
    const saved: SaveProxyInput[] = []
    api.parseProxyLine = async () => ({ kind: 'http', endpoint: '198.51.100.10:8080', user: 'u', password: 'p' })
    api.probeProxyProtocol = async () => { probeCalls++; return { result: 'socks5', fromScheme: false } }
    api.saveProxy = async input => { saved.push(input); return makeSaved(input) }

    const picked: SavedProxyView[] = []
    renderUi(h(NewProxyLine, { onSaved: p => picked.push(p) }))

    // Select SOCKS5 manually, then paste an explicit http:// URL: scheme must win.
    await userClick(screen.getByRole('button', { name: 'SOCKS5' }))
    fireEvent.change(screen.getByLabelText('Paste a proxy line'), { target: { value: 'http://u:p@198.51.100.10:8080' } })
    assert.ok(screen.getByText('From URL (HTTP)'))

    await userClick(screen.getByRole('button', { name: 'Add' }))
    await waitFor(() => assert.equal(picked.length, 1))
    assert.equal(probeCalls, 0, 'explicit scheme must trigger zero probe calls')
    assert.equal(saved[0]?.kind, 'http')
  })

  it('auto-detects SOCKS5 and passes profileId from ExitSection', async () => {
    const probes: [string, string | undefined][] = []
    const saved: SaveProxyInput[] = []
    const libraryList: SavedProxyView[] = []
    const bound: string[] = []
    api.listProxies = async () => [...libraryList]
    api.onProxyCheck = () => () => {}
    api.checkProxies = async () => []
    api.parseProxyLine = async () => ({ endpoint: '203.0.113.5:1080', user: 'alice', password: 'pw' })
    api.probeProxyProtocol = async (line, profileId) => {
      probes.push([line, profileId])
      return { result: 'socks5', fromScheme: false }
    }
    api.saveProxy = async input => {
      saved.push(input)
      const created = makeSaved(input, 'px-socks')
      libraryList.push(created)
      return created
    }
    api.bindSavedProxy = async (_id, proxyId) => {
      bound.push(proxyId)
      return profileWith('prof-42', { kind: 'socks5', endpoint: '203.0.113.5:1080', hasPassword: true, savedProxyId: proxyId })
    }

    renderUi(h(ExitSection, { profile: profileWith('prof-42', { kind: 'none', hasPassword: false }), onChange: () => {} }))
    await pickOption('Exit', 'Proxy (HTTP / SOCKS5)')
    await waitFor(() => assert.ok(screen.getByLabelText('Paste a proxy line')))

    fireEvent.change(screen.getByLabelText('Paste a proxy line'), { target: { value: '203.0.113.5:1080:alice:pw' } })
    await userClick(screen.getByRole('button', { name: 'Add' }))

    await waitFor(() => assert.deepEqual(bound, ['px-socks']))
    assert.deepEqual(probes, [['203.0.113.5:1080:alice:pw', 'prof-42']])
    assert.equal(saved[0]?.kind, 'socks5')
    assert.ok(!screen.queryByLabelText('Paste a proxy line'), 'inline add row hides after saving')
  })

  it('auto-detects HTTP on schemeless line', async () => {
    const saved: SaveProxyInput[] = []
    api.parseProxyLine = async () => ({ endpoint: '198.51.100.8:3128' })
    api.probeProxyProtocol = async () => ({ result: 'http', fromScheme: false })
    api.saveProxy = async input => { saved.push(input); return makeSaved(input, 'px-http') }

    const picked: SavedProxyView[] = []
    renderUi(h(NewProxyLine, { onSaved: p => picked.push(p) }))

    fireEvent.change(screen.getByLabelText('Paste a proxy line'), { target: { value: '198.51.100.8:3128' } })
    await userClick(screen.getByRole('button', { name: 'Add' }))
    await waitFor(() => assert.equal(picked.length, 1))
    assert.equal(saved[0]?.kind, 'http')
  })

  it('prompts to choose SOCKS5 or HTTP when unreachable and saves once chosen', async () => {
    let probeCalls = 0
    const saved: SaveProxyInput[] = []
    api.parseProxyLine = async () => ({ endpoint: '198.51.100.99:9999' })
    api.probeProxyProtocol = async () => {
      probeCalls++
      return { result: 'unreachable', why: 'proxyUnreachable', fromScheme: false }
    }
    api.saveProxy = async input => { saved.push(input); return makeSaved(input, 'px-manual') }

    const picked: SavedProxyView[] = []
    renderUi(h(NewProxyLine, { onSaved: p => picked.push(p) }))

    fireEvent.change(screen.getByLabelText('Paste a proxy line'), { target: { value: '198.51.100.99:9999' } })
    await userClick(screen.getByRole('button', { name: 'Add' }))

    assert.ok(await screen.findByText(/Choose SOCKS5 or HTTP above to save it anyway\./))
    assert.equal(saved.length, 0, 'unreachable proxy must never silently default to SOCKS5')
    assert.equal(probeCalls, 1)

    await userClick(screen.getByRole('button', { name: 'HTTP' }))
    await userClick(screen.getByRole('button', { name: 'Add' }))
    await waitFor(() => assert.equal(picked.length, 1))
    assert.equal(saved[0]?.kind, 'http')
    assert.equal(probeCalls, 1, 'manual choice does not re-probe')
  })

  it('fails closed on entryDown with whyWords reason and never saves', async () => {
    const saved: SaveProxyInput[] = []
    api.parseProxyLine = async () => ({ endpoint: '198.51.100.55:1080' })
    api.probeProxyProtocol = async () => ({ result: 'entryDown', why: 'entryUnreachable', fromScheme: false })
    api.saveProxy = async input => { saved.push(input); return makeSaved(input) }

    renderUi(h(NewProxyLine, { onSaved: () => {} }))

    fireEvent.change(screen.getByLabelText('Paste a proxy line'), { target: { value: '198.51.100.55:1080' } })
    await userClick(screen.getByRole('button', { name: 'Add' }))

    assert.ok(await screen.findByText(/The entry hop cannot be reached\./))
    assert.ok(screen.getByText(/Choose SOCKS5 or HTTP above to save it anyway\./))
    assert.equal(saved.length, 0)
  })
})

describe('NewProfileDialog and ProxyLibrarySection integration', () => {
  it('blocks submitNewProfile before createProfile when Auto probe is unreachable', async () => {
    let created = false
    api.parseProxyLine = async () => ({ endpoint: '198.51.100.77:8080' })
    api.probeProxyProtocol = async () => ({ result: 'unreachable', why: 'proxyTimedOut', fromScheme: false })
    api.createProfile = async () => { created = true; throw new Error('must not create profile') }

    await assert.rejects(
      submitNewProfile({
        name: 'probe-test',
        drawn: DRAWN,
        resources: DRAWN.resources,
        exitChoice: 'new-proxy',
        proxyLine: '198.51.100.77:8080',
        proxyProtocol: 'auto',
        pickedWg: null,
        place: 'here',
        server: '',
        folder: '',
        encrypted: false,
        installBrowser: false,
        browserOs: 'linux',
        browserMatchDevice: false,
        personaEnabled: false,
        agentsEnabled: true,
        vaultEnabled: false,
        cpuKey: null,
      }),
      (err: unknown) => err instanceof NetworkStepError && /Choose SOCKS5 or HTTP/.test(err.message),
    )
    assert.equal(created, false, 'createProfile must not run when protocol detection fails')
  })

  it('NewProfileDialog direct submit detects HTTP on schemeless line instead of defaulting to SOCKS5', async () => {
    api.drawDevice = async () => DRAWN
    api.listServers = async () => []
    api.listProxies = async () => []
    api.listTemplates = async () => []
    api.cpuModels = async () => []
    api.appSettings = async () => APP_SETTINGS
    api.listProfiles = async () => []
    api.listFolders = async () => []
    api.setBrowserInstalled = async () => ({} as Awaited<ReturnType<typeof api.setBrowserInstalled>>)
    api.startMachine = async () => {}
    api.checkStartResources = async () => ({ ok: true, warnings: [] })

    const exits: ExitInput[] = []
    api.parseProxyLine = async () => ({ endpoint: '203.0.113.40:8080', user: 'u', password: 'p' })
    api.probeProxyProtocol = async () => ({ result: 'http', fromScheme: false })
    api.createProfile = async (name, _d, resources, exit) => ({
      id: 'p-auto-http', name, state: 'stopped', exit, projects: 0, browserCap: 'notInstalled',
      hardware: { cpu: 'Neoverse-N1', cores: resources.cores, memoryMib: resources.memoryMib },
    }) as ProfileSummary
    api.setExit = async (_id, exit) => {
      exits.push(exit)
      return { exit: 'http' } as Awaited<ReturnType<typeof api.setExit>>
    }

    let createdId = ''
    await act(async () => {
      renderUi(h(NewProfileDialog, { open: true, onOpenChange: () => {}, onCreated: id => { createdId = id } }))
    })
    assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))

    await pickOption('Network', 'Proxy (HTTP / SOCKS5)')
    fireEvent.change(screen.getByLabelText('Paste a proxy line'), { target: { value: '203.0.113.40:8080:u:p' } })
    await userClick(screen.getByRole('button', { name: 'Create & Start' }))

    await waitFor(() => assert.equal(createdId, 'p-auto-http'))
    assert.deepEqual(exits, [{ kind: 'http', endpoint: '203.0.113.40:8080', user: 'u', password: 'p' }])
  })

  it('adds a single proxy from Settings -> Proxies via Add proxy row with auto-detect', async () => {
    const saved: SaveProxyInput[] = []
    api.listProxies = async () => []
    api.onProxyCheck = () => () => {}
    api.parseProxyLine = async () => ({ endpoint: '198.51.100.12:8080' })
    api.probeProxyProtocol = async () => ({ result: 'http', fromScheme: false })
    api.saveProxy = async input => { saved.push(input); return makeSaved(input, 'px-lib-1') }

    renderUi(h(ProxyLibrarySection))
    await userClick(await screen.findByRole('button', { name: 'Add proxy' }))

    fireEvent.change(screen.getByLabelText('Paste a proxy line'), { target: { value: '198.51.100.12:8080' } })
    await userClick(screen.getByRole('button', { name: 'Add' }))

    assert.ok(await screen.findByText('198.51.100.12:8080'))
    assert.equal(saved[0]?.kind, 'http')
    assert.ok(!screen.queryByLabelText('Paste a proxy line'), 'add row closes after save')
  })
})
