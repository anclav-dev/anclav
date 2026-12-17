/* Settings → General sanitized diagnostics button and pre-start RAM/disk warning dialog. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import { StartResourceHost } from '../src/app/StartResourceHost.tsx'
import { ControlHubStatusGrid } from '../src/features/profile/ControlHubStatusGrid.tsx'
import { ResourcesSection } from '../src/features/profile/ResourcesSection.tsx'
import { AboutSettings } from '../src/features/settings/components/AppSections.tsx'
import { api, type ProfileDetail } from '../src/shared/api.ts'
import { MIB } from '../src/shared/format.ts'
import { pressureSentences } from '../src/shared/host-pressure-words.ts'
import { startMachineWithCheck } from '../src/shared/start-resources.ts'

const saved = {
  copyDiagnostics: api.copyDiagnostics,
  checkStartResources: api.checkStartResources,
  startMachine: api.startMachine,
  usage: api.usage,
  diskUse: api.diskUse,
  listSnapshots: api.listSnapshots,
  exitAddress: api.exitAddress,
}

afterEach(() => {
  api.copyDiagnostics = saved.copyDiagnostics
  api.checkStartResources = saved.checkStartResources
  api.startMachine = saved.startMachine
  api.usage = saved.usage
  api.diskUse = saved.diskUse
  api.listSnapshots = saved.listSnapshots
  api.exitAddress = saved.exitAddress
})

describe('AboutSettings DiagnosticsRow', () => {
  it('invokes copyDiagnostics and shows copied feedback', async () => {
    let calls = 0
    api.usage = async () => ({
      machines: {},
      app: { memory: 10_000_000, cpu: 0 },
      total: { memory: 10_000_000, cpu: 0 },
    })
    api.copyDiagnostics = async () => {
      calls += 1
      return '=== anclav diagnostic report ===\n'
    }

    renderUi(h(AboutSettings, { value: { version: '0.2.0', build: 'release' } }))

    const btn = screen.getByRole('button', { name: 'Copy sanitized diagnostics' })
    await userClick(btn)

    await waitFor(() => assert.equal(calls, 1))
    assert.ok(await screen.findByRole('button', { name: 'Copied' }))
  })
})

describe('StartResourceHost pre-start RAM/disk warning', () => {
  it('starts immediately when host resources are healthy', async () => {
    const started: string[] = []
    api.checkStartResources = async () => ({ ok: true, warnings: [] })
    api.startMachine = async id => { started.push(id) }

    renderUi(h(StartResourceHost))

    const ok = await startMachineWithCheck('work')
    assert.equal(ok, true)
    assert.deepEqual(started, ['work'])
  })

  it('shows exact GB numbers on low RAM and lets user cancel or start anyway', async () => {
    const started: string[] = []
    api.checkStartResources = async () => ({
      ok: false,
      warnings: [{
        code: 'lowRam',
        profileMib: 4096,
        runningVmsMib: 4096,
        projectedVmsMib: 8192,
        hostTotalMib: 16_384,
        hostAvailableMib: 2048,
      }],
    })
    api.startMachine = async id => { started.push(id) }

    renderUi(h(StartResourceHost))

    // Cancel path does not call startMachine.
    const cancelRun = startMachineWithCheck('work')
    assert.ok(await screen.findByText('Low memory'))
    assert.ok(screen.getByText(/8 GB of 16 GB/))
    assert.ok(screen.getByText(/2 GB of memory is currently available/))
    await userClick(screen.getByRole('button', { name: 'Cancel' }))
    assert.equal(await cancelRun, false)
    assert.deepEqual(started, [])

    // Start anyway path invokes startMachine.
    const proceedRun = startMachineWithCheck('work')
    assert.ok(await screen.findByText('Low memory'))
    await userClick(screen.getByRole('button', { name: 'Start anyway' }))
    assert.equal(await proceedRun, true)
    assert.deepEqual(started, ['work'])
  })

  it('warns on low disk space too', async () => {
    const started: string[] = []
    api.checkStartResources = async () => ({
      ok: false,
      warnings: [{ code: 'lowDisk', freeMib: 2048, thresholdMib: 3815 }],
    })
    api.startMachine = async id => { started.push(id) }

    renderUi(h(StartResourceHost))

    const run = startMachineWithCheck('dev')
    assert.ok(await screen.findByText('Low disk space'))
    assert.ok(screen.getByText(/2.1 GB of free disk space/))
    assert.ok(screen.getByText(/below 4 GB recommended/))
    await userClick(screen.getByRole('button', { name: 'Start anyway' }))
    assert.equal(await run, true)
    assert.deepEqual(started, ['dev'])
  })

  it('shows the same 1000-based free disk figure across Resources, start warning and host pressure, and separates disk use from configured disk', async () => {
    const freeMib = 78 * 1024
    const profile: ProfileDetail = {
      id: 'disk-check', name: 'Disk Check', state: 'stopped', exit: 'none',
      hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 }, projects: 0,
      browserCap: 'ready', agentsEnabled: true, personaEnabled: false, vaultEnabled: false,
      components: ['browser'],
      device: {
        hostname: 'debian-disk', user: 'dev', cpu: 'neoverse-n1', timezone: 'UTC',
        locale: 'en_US.UTF-8', mac: '52:54:00:11:22:33',
        machineId: '11223344556677889900aabbccddeeff', diskSerial: 'disk01',
      },
      resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
      sizes: {
        maxCores: 8, minMemoryMib: 512, maxMemoryMib: 16384, comfortableMemoryMib: 12288,
        minDiskMib: 8192, comfortableDiskMib: freeMib, maxDiskMib: 524288,
        recommended: { cores: 4, memoryMib: 4096, diskMib: 65536 },
      },
      exitView: { kind: 'none', hasPassword: false }, exitPin: { mode: 'off' },
      sshAlias: 'anclav-disk-check', sshConfigEnabled: true, location: 'local', encrypted: false,
      hostBuildEnabled: false, hostBuildMode: 'off', stale: false, exitChanged: false, outdated: false,
      privacy: { presets: [], blocked: [] }, ports: [],
    }

    // 1. ResourcesSection free disk matches Finder / host pressure (83.8 GB), while host RAM & recommended stay 1024-based.
    api.listSnapshots = async () => []
    const resView = renderUi(h(ResourcesSection, { profile, onChange: () => {} }))
    assert.ok(screen.getByText('This computer: 16 GB · 8 cores · 83.8 GB free · Recommended: 4 GB · 4 cores · 64 GB'))
    resView.unmount()

    // 2. Host-pressure banner reports the exact same free disk string (83.8 GB).
    const [pressureLine] = pressureSentences(['disk'], {
      memory: 'none', cpu: 'none', disk: 'severe', diskFreeBytes: freeMib * MIB, heaviestProfiles: [],
    })
    assert.ok(pressureLine?.includes('83.8 GB'), pressureLine)

    // 3. StartResourceHost reports the exact same free disk string (83.8 GB).
    api.checkStartResources = async () => ({
      ok: false,
      warnings: [{ code: 'lowDisk', freeMib, thresholdMib: 3815 }],
    })
    api.startMachine = async () => {}
    const startView = renderUi(h(StartResourceHost))
    const pending = startMachineWithCheck('disk-check')
    assert.ok(await screen.findByText(/83.8 GB of free disk space/))
    await userClick(screen.getByRole('button', { name: 'Cancel' }))
    assert.equal(await pending, false)
    startView.unmount()

    // 4. ControlHubStatusGrid distinguishes measured disk use («2.5 GB», 1000) from configured capacity («of 64 GB», 1024).
    api.diskUse = async () => 2_500_000_000
    const measuredView = renderUi(h(ControlHubStatusGrid, {
      profile, running: false, onOpen: () => {},
    }))
    assert.ok(await screen.findByText('2.5 GB'))
    assert.ok(screen.getByText('of 64 GB'))
    measuredView.unmount()

    api.diskUse = async () => null
    const unmeasuredView = renderUi(h(ControlHubStatusGrid, {
      profile, running: false, onOpen: () => {},
    }))
    assert.ok(await screen.findByText('of 64 GB'))
    assert.equal(screen.queryByText('2.5 GB'), null)
    unmeasuredView.unmount()
  })

  it('cancelling queued prompt #1 promotes prompt #2 without double-settling, and unmount cancels pending', async () => {
    const started: string[] = []
    api.checkStartResources = async id => ({
      ok: false,
      warnings: id === 'first'
        ? [{ code: 'lowDisk', freeMib: 1024, thresholdMib: 4096 }]
        : [{ code: 'lowRam', profileMib: 4096, runningVmsMib: 4096, projectedVmsMib: 8192, hostTotalMib: 8192 }],
    })
    api.startMachine = async id => { started.push(id) }

    const rendered = renderUi(h(StartResourceHost))

    const first = startMachineWithCheck('first')
    const second = startMachineWithCheck('second')

    assert.ok(await screen.findByText('Low disk space'))
    await userClick(screen.getByRole('button', { name: 'Cancel' }))
    assert.equal(await first, false)

    // Prompt #2 must still be shown and confirmable (not cancelled by prompt #1's close).
    assert.ok(await screen.findByText('Low memory'))
    await userClick(screen.getByRole('button', { name: 'Start anyway' }))
    assert.equal(await second, true)
    assert.deepEqual(started, ['second'])

    // Unmounting while a prompt is open resolves it with false instead of hanging.
    const third = startMachineWithCheck('first')
    assert.ok(await screen.findByText('Low disk space'))
    rendered.unmount()
    assert.equal(await third, false)
  })
})
