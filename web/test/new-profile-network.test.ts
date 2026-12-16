/* Unified Network selector in «New profile» (`NewProfileNetworkField.tsx`):
   - Proxy (HTTP / SOCKS5) auto-saves and binds on Create without requiring an extra Add click
   - WireGuard picks a `.conf` via `pickServerWireguard` and forwards its opaque token to `createProfile`. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, userPress, waitFor } from './render.ts'
import { NewProfileDialog } from '../src/features/profiles/NewProfileDialog.tsx'
import { api, type AppSettings, type DrawnDevice, type ProfileSummary, type SavedProxyView } from '../src/shared/api.ts'
import { recommendedResources } from '../src/shared/device-sizes.ts'

const DRAWN: DrawnDevice = {
  device: { hostname: 'debian-4f1c', user: 'sam' },
  resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
  view: {
    hostname: 'debian-4f1c', user: 'sam', cpu: 'neoverse-n1', timezone: 'UTC', locale: 'en_US.UTF-8',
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
  updateHarnesses: true, menuBarIcon: true,
  ssh: { writeConfig: false, configPath: '~/.ssh/config', includeLine: '' },
  privacy: { keepDays: 7, usedMib: 0, fileMib: 5, stripUploadMetadata: false },
  about: { version: '0.1.0', build: 'test' },
}

const saved = {
  drawDevice: api.drawDevice, listServers: api.listServers, listProxies: api.listProxies,
  listTemplates: api.listTemplates, cpuModels: api.cpuModels, appSettings: api.appSettings,
  createProfile: api.createProfile, parseProxyLine: api.parseProxyLine, saveProxy: api.saveProxy,
  deleteProxy: api.deleteProxy, bindSavedProxy: api.bindSavedProxy, setBrowserInstalled: api.setBrowserInstalled,
  pickServerWireguard: api.pickServerWireguard, listProfiles: api.listProfiles, listFolders: api.listFolders,
  startMachine: api.startMachine, checkStartResources: api.checkStartResources,
}

afterEach(() => { Object.assign(api, saved) })

function setup() {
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
}

async function pickOption(label: string, optionName: string) {
  const trigger = screen.getByRole('combobox', { name: label })
  await act(async () => {
    fireEvent.pointerDown(trigger, { pointerType: 'mouse', button: 0 })
    fireEvent.mouseDown(trigger, { button: 0 })
    fireEvent.click(trigger)
  })
  const item = await screen.findByRole('option', { name: optionName })
  await userPress(item)
}

describe('NewProfileDialog unified Network selector and recommended resources', () => {
  it('auto-saves and binds a pasted proxy line directly on Create without pressing Add', async () => {
    setup()
    const bound: [string, string][] = []
    api.parseProxyLine = async () => ({ kind: 'socks5', endpoint: '1.2.3.4:1080', user: 'u', password: 'p' })
    api.saveProxy = async (): Promise<SavedProxyView> => ({
      id: 'px-auto', kind: 'socks5', endpoint: '1.2.3.4:1080', hasPassword: true, names: 'proxy', profileCount: 0, profiles: [],
    })
    api.createProfile = async (name, _d, resources, exit) => ({
      id: 'p-px', name, state: 'stopped', exit, projects: 0, browserCap: 'notInstalled',
      hardware: { cpu: 'Neoverse-N1', cores: resources.cores, memoryMib: resources.memoryMib },
    }) as ProfileSummary
    api.bindSavedProxy = async (pid, pxId) => {
      bound.push([pid, pxId])
      return {} as Awaited<ReturnType<typeof api.bindSavedProxy>>
    }

    let createdId = ''
    await act(async () => {
      renderUi(h(NewProfileDialog, { open: true, onOpenChange: () => {}, onCreated: id => { createdId = id } }))
    })
    assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))

    await pickOption('Network', 'Proxy (HTTP / SOCKS5)')
    const createBtn = screen.getByRole('button', { name: 'Create & Start' }) as HTMLButtonElement
    assert.equal(createBtn.disabled, true, 'Create waits for a proxy line')

    fireEvent.change(screen.getByLabelText('Paste a proxy line'), { target: { value: 'socks5://u:p@1.2.3.4:1080' } })
    assert.equal(createBtn.disabled, false)

    await userClick(createBtn)
    await waitFor(() => assert.equal(createdId, 'p-px'))
    assert.deepEqual(bound, [['p-px', 'px-auto']])
  })

  it('picks a WireGuard .conf file inline and passes its opaque token to createProfile', async () => {
    setup()
    let receivedToken: string | null | undefined
    api.pickServerWireguard = async () => ({ token: 'wg-tok-123', endpoint: 'vpn.example:51820', address: '10.66.0.2/32' })
    api.createProfile = async (name, _d, resources, exit, _s, _f, _e, _p, _a, wgToken) => {
      receivedToken = wgToken
      return {
        id: 'p-wg', name, state: 'stopped', exit, projects: 0, browserCap: 'notInstalled',
        hardware: { cpu: 'Neoverse-N1', cores: resources.cores, memoryMib: resources.memoryMib },
      } as ProfileSummary
    }

    let createdId = ''
    await act(async () => {
      renderUi(h(NewProfileDialog, { open: true, onOpenChange: () => {}, onCreated: id => { createdId = id } }))
    })
    assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))

    await pickOption('Network', 'WireGuard')
    const createBtn = screen.getByRole('button', { name: 'Create & Start' }) as HTMLButtonElement
    assert.equal(createBtn.disabled, true, 'Create waits for a .conf file')

    await userClick(screen.getByRole('button', { name: 'Choose .conf…' }))
    assert.ok(await screen.findByText('vpn.example:51820'))
    assert.equal(createBtn.disabled, false)

    await userClick(createBtn)
    await waitFor(() => assert.equal(createdId, 'p-wg'))
    assert.equal(receivedToken, 'wg-tok-123')
  })

  it('rolls back newly saved inline proxy and routes createProfile errors to the Name field', async () => {
    setup()
    const deleted: [string, boolean][] = []
    api.parseProxyLine = async () => ({ kind: 'socks5', endpoint: '1.2.3.4:1080', user: 'u', password: 'p' })
    api.saveProxy = async (): Promise<SavedProxyView> => ({
      id: 'px-temp', kind: 'socks5', endpoint: '1.2.3.4:1080', hasPassword: true, names: 'proxy', profileCount: 0, profiles: [],
    })
    api.deleteProxy = async (id, detach) => { deleted.push([id, detach]) }
    api.createProfile = async () => { throw new Error('Profile name already exists') }

    await act(async () => {
      renderUi(h(NewProfileDialog, { open: true, onOpenChange: () => {}, onCreated: () => {} }))
    })
    assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))

    await pickOption('Network', 'Proxy (HTTP / SOCKS5)')
    const proxyInput = screen.getByLabelText('Paste a proxy line')
    fireEvent.change(proxyInput, { target: { value: 'socks5://u:p@1.2.3.4:1080' } })
    await userClick(screen.getByRole('button', { name: 'Create & Start' }))

    await waitFor(() => assert.deepEqual(deleted, [['px-temp', true]]))
    assert.ok(await screen.findByText('Profile name already exists'))
    assert.equal(screen.getByRole('textbox', { name: 'Name' }).getAttribute('aria-invalid'), 'true')
    assert.equal(proxyInput.getAttribute('aria-invalid'), null, 'createProfile errors do not mark proxy invalid')
  })

  it('computes hardware-aware recommendedResources without exceeding comfortable limits', () => {
    const rec = recommendedResources({
      maxCores: 12,
      minMemoryMib: 512,
      maxMemoryMib: 32768,
      comfortableMemoryMib: 24576,
      minDiskMib: 8192,
      comfortableDiskMib: 300 * 1024,
      maxDiskMib: 512 * 1024,
    })
    assert.deepEqual(rec, { cores: 6, memoryMib: 8192, diskMib: 128 * 1024 })
  })

  it('offers a searchable bounded saved-proxies picker when >4 proxies exist without bloating ExitSelect', async () => {
    setup()
    const proxies: SavedProxyView[] = Array.from({ length: 6 }, (_, i) => ({
      id: `px-${i + 1}`,
      name: i === 4 ? 'Tokyo Residential' : `Node ${i + 1}`,
      kind: i % 2 === 0 ? 'socks5' : 'http',
      endpoint: `203.0.113.${i + 10}:1080`,
      hasPassword: true,
      names: 'proxy',
      profileCount: 0,
      profiles: [],
    }))
    api.listProxies = async () => proxies
    const bound: [string, string][] = []
    api.createProfile = async (name, _d, resources, exit) => ({
      id: 'p-saved-px', name, state: 'stopped', exit, projects: 0, browserCap: 'notInstalled',
      hardware: { cpu: 'Neoverse-N1', cores: resources.cores, memoryMib: resources.memoryMib },
    }) as ProfileSummary
    api.bindSavedProxy = async (pid, pxId) => {
      bound.push([pid, pxId])
      return {} as Awaited<ReturnType<typeof api.bindSavedProxy>>
    }

    let createdId = ''
    await act(async () => {
      renderUi(h(NewProfileDialog, { open: true, onOpenChange: () => {}, onCreated: id => { createdId = id } }))
    })
    assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))

    await pickOption('Network', 'Proxy (HTTP / SOCKS5)')
    const search = await screen.findByRole('textbox', { name: 'Search saved proxies…' })
    fireEvent.change(search, { target: { value: 'tokyo' } })
    const tokyoRow = screen.getByRole('button', { name: /Tokyo Residential/ })
    assert.equal(screen.queryByRole('button', { name: /Node 1/ }), null)

    await userClick(tokyoRow)
    assert.equal(tokyoRow.getAttribute('aria-pressed'), 'true')
    assert.ok(screen.getByRole('combobox', { name: 'Network' }).textContent?.includes('Tokyo Residential'))

    await userClick(screen.getByRole('button', { name: 'Create & Start' }))
    await waitFor(() => assert.equal(createdId, 'p-saved-px'))
    assert.deepEqual(bound, [['p-saved-px', 'px-5']])
  })
})
