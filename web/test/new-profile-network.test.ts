/* Unified Network selector in «New profile» (`NewProfileNetworkField.tsx`):
   - Proxy (HTTP / SOCKS5) auto-saves and binds on Create without requiring an extra Add click
   - WireGuard picks a `.conf` via `pickServerWireguard` and forwards its opaque token to `createProfile`. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, userPress, waitFor } from './render.ts'
import { NewProfileDialog } from '../src/features/profiles/NewProfileDialog.tsx'
import { ExitInlineDetails } from '../src/features/profiles/NewProfileNetworkField.tsx'
import { NetworkStepError, submitNewProfile } from '../src/features/profiles/new-profile-submit.ts'
import { api, type AppSettings, type DrawnDevice, type ExitInput, type ProfileSummary, type SavedProxyView } from '../src/shared/api.ts'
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
  updateHarnesses: true, menuBarIcon: true, toolAskAlert: 'notify',
  ssh: { writeConfig: false, configPath: '~/.ssh/config', includeLine: '' },
  privacy: { keepDays: 7, usedMib: 0, fileMib: 5, stripUploadMetadata: false },
  about: { version: '0.1.0', build: 'test' },
}

const saved = {
  drawDevice: api.drawDevice, listServers: api.listServers, listProxies: api.listProxies,
  listTemplates: api.listTemplates, cpuModels: api.cpuModels, appSettings: api.appSettings,
  createProfile: api.createProfile, parseProxyLine: api.parseProxyLine, saveProxy: api.saveProxy,
  deleteProxy: api.deleteProxy, bindSavedProxy: api.bindSavedProxy, setBrowserInstalled: api.setBrowserInstalled,
  setExit: api.setExit, deleteProfile: api.deleteProfile,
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
  it('saves a pasted proxy line as the new profile\'s exit once the profile exists', async () => {
    setup()
    const order: string[] = []
    const exits: ExitInput[] = []
    api.parseProxyLine = async () => ({ kind: 'socks5', endpoint: '1.2.3.4:1080', user: 'u', password: 'p' })
    api.saveProxy = async () => { throw new Error('the library is written through setExit') }
    api.createProfile = async (name, _d, resources, exit) => {
      order.push('create')
      return {
        id: 'p-px', name, state: 'stopped', exit, projects: 0, browserCap: 'notInstalled',
        hardware: { cpu: 'Neoverse-N1', cores: resources.cores, memoryMib: resources.memoryMib },
      } as ProfileSummary
    }
    api.setExit = async (id, exit) => {
      order.push(`exit:${id}`)
      exits.push(exit)
      return { exit: 'socks5' } as Awaited<ReturnType<typeof api.setExit>>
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
    assert.deepEqual(order, ['create', 'exit:p-px'])
    assert.deepEqual(exits, [{ kind: 'socks5', endpoint: '1.2.3.4:1080', user: 'u', password: 'p' }],
      'the pasted password reaches the library entry as a normal exit save does')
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

  it('touches no saved proxy when the profile is not made, and routes the error to the Name field', async () => {
    setup()
    const touched: string[] = []
    api.parseProxyLine = async () => ({ kind: 'socks5', endpoint: '1.2.3.4:1080', user: 'u', password: 'p' })
    api.saveProxy = async () => { touched.push('save'); throw new Error('unexpected') }
    api.deleteProxy = async () => { touched.push('delete') }
    api.setExit = async () => { touched.push('exit'); throw new Error('unexpected') }
    api.createProfile = async () => { throw new Error('Profile name already exists') }

    await act(async () => {
      renderUi(h(NewProfileDialog, { open: true, onOpenChange: () => {}, onCreated: () => {} }))
    })
    assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))

    await pickOption('Network', 'Proxy (HTTP / SOCKS5)')
    const proxyInput = screen.getByLabelText('Paste a proxy line')
    fireEvent.change(proxyInput, { target: { value: 'socks5://u:p@1.2.3.4:1080' } })
    await userClick(screen.getByRole('button', { name: 'Create & Start' }))

    assert.ok(await screen.findByText('Profile name already exists'))
    assert.deepEqual(touched, [], 'the Proxy Library is never written for a profile that was not made')
    assert.equal(screen.getByRole('textbox', { name: 'Name' }).getAttribute('aria-invalid'), 'true')
    assert.equal(proxyInput.getAttribute('aria-invalid'), null, 'createProfile errors do not mark proxy invalid')
  })

  it('drops the new profile and keeps the dialog on the network field when the proxy cannot be saved', async () => {
    setup()
    const deletedProfiles: string[] = []
    api.parseProxyLine = async () => ({ kind: 'socks5', endpoint: '1.2.3.4:1080', user: 'u', password: 'p' })
    api.createProfile = async (name, _d, resources, exit) => ({
      id: 'p-bad-px', name, state: 'stopped', exit, projects: 0, browserCap: 'notInstalled',
      hardware: { cpu: 'Neoverse-N1', cores: resources.cores, memoryMib: resources.memoryMib },
    }) as ProfileSummary
    api.setExit = async () => { throw new Error('The secret store is locked') }
    api.deleteProfile = async id => { deletedProfiles.push(id) }

    await act(async () => {
      renderUi(h(NewProfileDialog, { open: true, onOpenChange: () => {}, onCreated: () => {} }))
    })
    assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))
    await pickOption('Network', 'Proxy (HTTP / SOCKS5)')
    fireEvent.change(screen.getByLabelText('Paste a proxy line'), { target: { value: 'socks5://u:p@1.2.3.4:1080' } })
    await userClick(screen.getByRole('button', { name: 'Create & Start' }))

    assert.ok((await screen.findAllByText('The secret store is locked')).length >= 1)
    assert.deepEqual(deletedProfiles, ['p-bad-px'])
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

  it('picks a saved proxy with the app\'s one proxy picker without bloating ExitSelect', async () => {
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
    await waitFor(() => assert.equal((screen.getByRole('combobox', { name: 'Proxy' }) as HTMLButtonElement).disabled, false))
    await pickOption('Proxy', 'Tokyo Residential SOCKS5 · 203.0.113.14:1080')
    assert.ok(screen.getByRole('combobox', { name: 'Network' }).textContent?.includes('Tokyo Residential'))

    await userClick(screen.getByRole('button', { name: 'Create & Start' }))
    await waitFor(() => assert.equal(createdId, 'p-saved-px'))
    assert.deepEqual(bound, [['p-saved-px', 'px-5']])
  })

  it('switches from a saved proxy to Add new…, disables Create while empty, and binds the new proxy on submit', async () => {
    setup()
    const proxies: SavedProxyView[] = [{
      id: 'p1', name: 'Old Proxy', kind: 'socks5', endpoint: '203.0.113.10:1080',
      hasPassword: false, names: 'proxy', profileCount: 0, profiles: [],
    }]
    api.listProxies = async () => proxies
    const bound: [string, string][] = []
    const exits: ExitInput[] = []
    api.parseProxyLine = async () => ({ kind: 'http', endpoint: '198.51.100.7:8080', user: 'u2', password: 'p2' })
    api.createProfile = async (name, _d, resources, exit) => ({
      id: 'p-switch-px', name, state: 'stopped', exit, projects: 0, browserCap: 'notInstalled',
      hardware: { cpu: 'Neoverse-N1', cores: resources.cores, memoryMib: resources.memoryMib },
    }) as ProfileSummary
    api.bindSavedProxy = async (pid, pxId) => {
      bound.push([pid, pxId])
      return { exit: 'socks5' } as Awaited<ReturnType<typeof api.bindSavedProxy>>
    }
    api.setExit = async (_id, exit) => {
      exits.push(exit)
      return { exit: exit.kind } as Awaited<ReturnType<typeof api.setExit>>
    }

    let createdId = ''
    await act(async () => {
      renderUi(h(NewProfileDialog, { open: true, onOpenChange: () => {}, onCreated: id => { createdId = id } }))
    })
    assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))

    await pickOption('Network', 'Proxy (HTTP / SOCKS5)')
    await waitFor(() => assert.equal((screen.getByRole('combobox', { name: 'Proxy' }) as HTMLButtonElement).disabled, false))
    await pickOption('Proxy', 'Old Proxy SOCKS5 · 203.0.113.10:1080')
    const createBtn = screen.getByRole('button', { name: 'Create' }) as HTMLButtonElement
    assert.equal(createBtn.disabled, false)

    await pickOption('Proxy', 'Add new…')
    assert.equal(createBtn.disabled, true, 'switching to Add new… clears saved proxy and disables Create until a line is entered')

    fireEvent.change(screen.getByLabelText('Paste a proxy line'), { target: { value: 'http://u2:p2@198.51.100.7:8080' } })
    assert.equal(createBtn.disabled, false)

    await userClick(createBtn)
    await waitFor(() => assert.equal(createdId, 'p-switch-px'))
    assert.deepEqual(bound, [], 'old saved proxy must not be bound')
    assert.deepEqual(exits, [{ kind: 'http', endpoint: '198.51.100.7:8080', user: 'u2', password: 'p2' }])
  })

  it('rolls back the created profile and throws NetworkStepError when bindSavedProxy fails, and keeps updated exit on success', async () => {
    setup()
    const deleted: string[] = []
    api.createProfile = async (name, _d, resources, exit) => ({
      id: 'p-bind-fail', name, state: 'stopped', exit, projects: 0, browserCap: 'notInstalled',
      hardware: { cpu: 'Neoverse-N1', cores: resources.cores, memoryMib: resources.memoryMib },
    }) as ProfileSummary
    api.deleteProfile = async id => { deleted.push(id) }
    api.bindSavedProxy = async () => { throw new Error('Proxy not found') }

    const baseOpts = {
      name: 'demo', drawn: DRAWN, resources: DRAWN.resources, exitChoice: 'proxy:px-1' as const,
      proxyLine: '', pickedWg: null, place: 'here' as const, server: '', folder: '', encrypted: false,
      installBrowser: false, browserOs: 'linux' as const, browserMatchDevice: false,
      personaEnabled: false, agentsEnabled: false, vaultEnabled: false, cpuKey: null,
    }
    await assert.rejects(() => submitNewProfile(baseOpts), err => err instanceof NetworkStepError && err.message === 'Proxy not found')
    assert.deepEqual(deleted, ['p-bind-fail'])

    api.bindSavedProxy = async () => ({ exit: 'socks5' }) as Awaited<ReturnType<typeof api.bindSavedProxy>>
    const ok = await submitNewProfile(baseOpts)
    assert.equal(ok.exit, 'socks5', 'returned summary keeps the bound proxy exit kind')
  })

  it('shows a hint when SSH Proxy is selected on Server location before a server is chosen', () => {
    renderUi(h(ExitInlineDetails, {
      value: 'ssh',
      proxyLine: '',
      onProxyLine: () => {},
      proxyError: '',
      onProxyError: () => {},
      pickedWg: null,
      onPickedWg: () => {},
      onChange: () => {},
      onProxyAdded: () => {},
      placedOn: '',
    }))
    assert.ok(screen.getByText('Choose a server first to configure the SSH Proxy exit.'))
  })
})
