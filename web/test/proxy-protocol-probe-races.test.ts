/* Regression tests for proxy protocol probe review fixes:
   - Finding #2: `entryDown` includes manual recovery hint; `forEntryHop` skips remote probing
     of loopback hosts (`127.0.0.1`, `localhost`, `[::1]`) without calling `probeProxyProtocol`.
   - Finding #3: Unmounting `NewProxyLine` or picking an existing saved proxy cancels an in-flight
     probe before `saveProxy` / `onSaved` runs.
   - Finding #4: Closing `NewProfileDialog` while probing aborts before `createProfile`;
     `Add` is disabled while `Create` is in flight.
   - Finding #5: `NetworkStepError` renders only on the proxy field, never duplicated under Name. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'
import { useState } from 'react'

import { act, fireEvent, h, renderUi, screen, userClick, userPress, waitFor } from './render.ts'
import { NewProfileDialog } from '../src/features/profiles/NewProfileDialog.tsx'
import {
  api, type AppSettings, type DrawnDevice, type ProbeProxyProtocolResult,
  type ProfileSummary, type SaveProxyInput, type SavedProxyView,
} from '../src/shared/api.ts'
import { NewProxyLine, ProxyPicker } from '../src/shared/proxy-pick.tsx'

const savedApi = {
  parseProxyLine: api.parseProxyLine,
  probeProxyProtocol: api.probeProxyProtocol,
  saveProxy: api.saveProxy,
  listProxies: api.listProxies,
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

afterEach(() => { Object.assign(api, savedApi) })

const DRAWN: DrawnDevice = {
  device: { hostname: 'debian-9c10', user: 'sam' },
  resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
  view: {
    hostname: 'debian-9c10', user: 'sam', cpu: 'neoverse-n1', timezone: 'UTC', locale: 'en_US.UTF-8',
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

const EXISTING: SavedProxyView = {
  id: 'px-existing', name: 'Existing', kind: 'socks5', endpoint: '198.51.100.1:1080',
  hasPassword: false, names: 'proxy', profileCount: 0, profiles: [],
}

function makeSaved(input: SaveProxyInput, id = 'px-new'): SavedProxyView {
  return {
    id, kind: input.kind, endpoint: input.endpoint, user: input.user,
    hasPassword: Boolean(input.password), names: 'proxy', profileCount: 0, profiles: [],
  }
}

function setupDialogApi() {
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
  await userPress(await screen.findByRole('option', { name: optionName }))
}

describe('proxy protocol probe review regression fixes', () => {
  it('skips remote Auto probing for loopback entry-hop proxies and lets user save manually', async () => {
    let probeCalls = 0
    const saved: SaveProxyInput[] = []
    api.parseProxyLine = async () => ({ endpoint: '127.0.0.1:1080' })
    api.probeProxyProtocol = async () => { probeCalls++; return { result: 'http', fromScheme: false } }
    api.saveProxy = async input => { saved.push(input); return makeSaved(input) }

    const picked: SavedProxyView[] = []
    renderUi(h(NewProxyLine, { forEntryHop: true, onSaved: p => picked.push(p) }))

    fireEvent.change(screen.getByLabelText('Paste a proxy line'), { target: { value: '127.0.0.1:1080' } })
    await userClick(screen.getByRole('button', { name: 'Add' }))

    assert.ok(await screen.findByText(/Local proxies cannot be auto-detected here\./))
    assert.ok(screen.getByText(/Choose SOCKS5 or HTTP above to save it anyway\./))
    assert.equal(probeCalls, 0, 'loopback entry proxy must never probe through a remote entry hop')
    assert.equal(saved.length, 0)

    await userClick(screen.getByRole('button', { name: 'SOCKS5' }))
    await userClick(screen.getByRole('button', { name: 'Add' }))
    await waitFor(() => assert.equal(picked.length, 1))
    assert.equal(saved[0]?.kind, 'socks5')
    assert.equal(probeCalls, 0)
  })

  it('cancels an in-flight NewProxyLine probe when the user picks an existing saved proxy', async () => {
    let resolveProbe!: (res: ProbeProxyProtocolResult) => void
    let saveCalls = 0
    const picked: string[] = []
    api.parseProxyLine = async () => ({ endpoint: '203.0.113.20:1080' })
    api.probeProxyProtocol = () => new Promise(resolve => { resolveProbe = resolve })
    api.saveProxy = async input => { saveCalls++; return makeSaved(input, 'px-late') }

    renderUi(h(ProxyPicker, { proxies: [EXISTING], value: null, onPick: p => picked.push(p.id) }))
    await pickOption('Proxy', 'Add new…')
    fireEvent.change(screen.getByLabelText('Paste a proxy line'), { target: { value: '203.0.113.20:1080' } })
    await userClick(screen.getByRole('button', { name: 'Add' }))
    await screen.findByRole('button', { name: /Detecting…/ })

    // User switches to an existing proxy while the probe is still pending.
    await pickOption('Proxy', 'Existing SOCKS5 · 198.51.100.1:1080')
    assert.deepEqual(picked, ['px-existing'])

    await act(async () => {
      resolveProbe({ result: 'socks5', fromScheme: false })
      await Promise.resolve()
    })
    assert.equal(saveCalls, 0, 'cancelled probe must not call saveProxy')
    assert.deepEqual(picked, ['px-existing'], 'cancelled probe must not override picked proxy')
  })

  it('aborts NewProfileDialog direct submit before createProfile when dialog closes during probe', async () => {
    setupDialogApi()
    let resolveProbe!: (res: ProbeProxyProtocolResult) => void
    let createCalls = 0
    api.parseProxyLine = async () => ({ endpoint: '203.0.113.44:8080' })
    api.probeProxyProtocol = () => new Promise(resolve => { resolveProbe = resolve })
    api.createProfile = async () => {
      createCalls++
      return { id: 'p-leak' } as ProfileSummary
    }

    function DialogHost() {
      const [open, setOpen] = useState(true)
      return h(NewProfileDialog, { open, onOpenChange: setOpen, onCreated: () => {} })
    }
    renderUi(h(DialogHost))
    assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))
    await pickOption('Network', 'Proxy (HTTP / SOCKS5)')
    fireEvent.change(screen.getByLabelText('Paste a proxy line'), { target: { value: '203.0.113.44:8080' } })

    const createBtn = screen.getByRole('button', { name: 'Create & Start' })
    await userClick(createBtn)

    // While creating/probing, inline Add button is disabled so both cannot race.
    assert.equal((screen.getByRole('button', { name: 'Add' }) as HTMLButtonElement).disabled, true)

    // Close the dialog via Cancel before the probe finishes.
    await userClick(screen.getByRole('button', { name: 'Cancel' }))
    await act(async () => {
      resolveProbe({ result: 'http', fromScheme: false })
      await Promise.resolve()
    })
    assert.equal(createCalls, 0, 'closing dialog while probing must abort before createProfile')
  })

  it('shows proxy probe errors only under the proxy field, never duplicated under Name', async () => {
    setupDialogApi()
    api.parseProxyLine = async () => ({ endpoint: '198.51.100.88:8080' })
    api.probeProxyProtocol = async () => ({ result: 'unreachable', why: 'proxyUnreachable', fromScheme: false })

    await act(async () => {
      renderUi(h(NewProfileDialog, { open: true, onOpenChange: () => {}, onCreated: () => {} }))
    })
    assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))
    await pickOption('Network', 'Proxy (HTTP / SOCKS5)')
    fireEvent.change(screen.getByLabelText('Paste a proxy line'), { target: { value: '198.51.100.88:8080' } })

    await userClick(screen.getByRole('button', { name: 'Create & Start' }))
    const matches = await screen.findAllByText(/Choose SOCKS5 or HTTP above to save it anyway\./)
    assert.equal(matches.length, 1, 'probe error must not be duplicated under the Name field')
    assert.equal(screen.getByLabelText('Paste a proxy line').getAttribute('aria-invalid'), 'true')
    assert.equal(screen.getByRole('textbox', { name: 'Name' }).getAttribute('aria-invalid'), null)
  })
})
