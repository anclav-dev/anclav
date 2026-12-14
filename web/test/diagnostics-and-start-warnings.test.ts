/* Settings → General sanitized diagnostics button and pre-start RAM/disk warning dialog. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import { StartResourceHost } from '../src/app/StartResourceHost.tsx'
import { AboutSettings } from '../src/features/settings/components/AppSections.tsx'
import { api } from '../src/shared/api.ts'
import { startMachineWithCheck } from '../src/shared/start-resources.ts'

const saved = {
  copyDiagnostics: api.copyDiagnostics,
  checkStartResources: api.checkStartResources,
  startMachine: api.startMachine,
  usage: api.usage,
}

afterEach(() => {
  api.copyDiagnostics = saved.copyDiagnostics
  api.checkStartResources = saved.checkStartResources
  api.startMachine = saved.startMachine
  api.usage = saved.usage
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
      warnings: [{ code: 'lowDisk', freeMib: 2048, thresholdMib: 4096 }],
    })
    api.startMachine = async id => { started.push(id) }

    renderUi(h(StartResourceHost))

    const run = startMachineWithCheck('dev')
    assert.ok(await screen.findByText('Low disk space'))
    assert.ok(screen.getByText(/2 GB of free disk space/))
    await userClick(screen.getByRole('button', { name: 'Start anyway' }))
    assert.equal(await run, true)
    assert.deepEqual(started, ['dev'])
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
