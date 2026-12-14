/* Profile ready check: 1-line summary formatting and ReadyCheckRow / OverviewSection
   interaction for all-pass, offline, non-agent, stopped, endpoint failure, and leak failure. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import { api, type ProfileDetail, type ReadyCheckView } from '../src/shared/api.ts'
import { setLangForTests } from '../src/shared/i18n/index.ts'
import { ru } from '../src/shared/i18n/ru.ts'
import { OverviewSection } from '../src/features/profile/OverviewSection.tsx'
import { ReadyCheckRow } from '../src/features/profile/ReadyCheckRow.tsx'
import { hasReadyDetails, readySummary, readyTone } from '../src/features/profile/ready-words.ts'

function sampleProfile(overrides: Partial<ProfileDetail> = {}): ProfileDetail {
  return {
    id: 'work',
    name: 'Work',
    state: 'running',
    exit: 'socks5',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    projects: 0,
    browserCap: 'notInstalled',
    sshAlias: 'anclav-work',
    sshConfigEnabled: true,
    location: 'local',
    encrypted: false,
    hostBuildEnabled: false,
    hostBuildMode: 'off',
    agentsEnabled: true,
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
    exitView: { kind: 'socks5', endpoint: 'proxy.example:1080', hasPassword: false },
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
    ...overrides,
  }
}

describe('ready-words', () => {
  afterEach(() => setLangForTests('en'))

  it('formats all-pass, offline, non-agent, stopped, warn, and leak summaries', () => {
    const allPass: ReadyCheckView = {
      status: 'ready',
      isolation: { state: 'ok', leaks: 0, checks: 20 },
      network: {
        state: 'endpoints',
        reachable: 7,
        total: 7,
        hosts: [{ host: 'api.anthropic.com', port: 443, outcome: 'open', harnesses: ['claude-code'], endpoints: [] }],
      },
      elapsedMs: 310,
      at: 1_700_000_000,
    }
    assert.equal(readySummary(allPass), 'Ready · 0 leaks · 7/7 endpoints')
    assert.equal(readyTone(allPass, false), 'ok')
    assert.equal(hasReadyDetails(allPass), true)

    const offline: ReadyCheckView = {
      status: 'ready',
      isolation: { state: 'ok', leaks: 0, checks: 20 },
      network: { state: 'offline', reachable: 0, total: 0 },
      elapsedMs: 120,
      at: 1_700_000_000,
    }
    assert.equal(readySummary(offline), 'Ready · 0 leaks · Offline')
    assert.equal(readyTone(offline, false), 'ok')
    assert.equal(hasReadyDetails(offline), false)

    const nonAgentVerified: ReadyCheckView = {
      status: 'ready',
      isolation: { state: 'ok', leaks: 0, checks: 20 },
      network: { state: 'exitVerified', reachable: 0, total: 0 },
      elapsedMs: 140,
      at: 1_700_000_000,
    }
    assert.equal(readySummary(nonAgentVerified), 'Ready · 0 leaks · Exit verified')

    const nonAgentSkipped: ReadyCheckView = {
      status: 'ready',
      isolation: { state: 'ok', leaks: 0, checks: 20 },
      network: { state: 'skipped', reachable: 0, total: 0 },
      elapsedMs: 110,
      at: 1_700_000_000,
    }
    assert.equal(readySummary(nonAgentSkipped), 'Ready · 0 leaks · Agents off')

    const stopped: ReadyCheckView = {
      status: 'stopped',
      isolation: { state: 'stopped', leaks: 0, checks: 0 },
      network: { state: 'skipped', reachable: 0, total: 0 },
      elapsedMs: 1,
      at: 1_700_000_000,
    }
    assert.equal(readySummary(stopped), 'Stopped')
    assert.equal(readyTone(stopped, false), 'off')

    const endpointWarn: ReadyCheckView = {
      status: 'warn',
      isolation: { state: 'ok', leaks: 0, checks: 20 },
      network: { state: 'endpoints', reachable: 1, total: 2 },
      elapsedMs: 250,
      at: 1_700_000_000,
    }
    assert.equal(readySummary(endpointWarn), 'Needs attention · 0 leaks · 1/2 endpoints')
    assert.equal(readyTone(endpointWarn, false), 'attention')

    const leakFail: ReadyCheckView = {
      status: 'fail',
      isolation: {
        state: 'fail',
        leaks: 1,
        checks: 20,
        findings: [{ kind: 'hostValue', what: 'user', value: 'alice' }],
      },
      network: { state: 'offline', reachable: 0, total: 0 },
      elapsedMs: 190,
      at: 1_700_000_000,
    }
    assert.equal(readySummary(leakFail), 'Failed · 1 leak · Offline')
    assert.equal(readyTone(leakFail, false), 'broken')
    assert.equal(hasReadyDetails(leakFail), true)

    setLangForTests('ru', ru)
    assert.equal(readySummary(offline), 'Готово · 0 утечек · Офлайн')
  })
})

describe('ReadyCheckRow', () => {
  it('disables Check with clear subtitle when the machine is stopped', () => {
    renderUi(h(ReadyCheckRow, { profile: sampleProfile({ state: 'stopped' }), running: false }))
    assert.ok(screen.getByText('Ready check'))
    assert.ok(screen.getByText('Start the machine to run a ready check.'))
    const btn = screen.getByRole('button', { name: 'Check' }) as HTMLButtonElement
    assert.equal(btn.disabled, true)
  })

  it('runs check on click and shows Ready · 0 leaks · 2/2 endpoints with Re-check', async () => {
    const orig = api.profileReadyCheck
    const calls: string[] = []
    api.profileReadyCheck = id => {
      calls.push(id)
      return Promise.resolve({
        status: 'ready',
        isolation: { state: 'ok', leaks: 0, checks: 20 },
        network: {
          state: 'endpoints',
          reachable: 2,
          total: 2,
          hosts: [
            { host: 'api.anthropic.com', port: 443, outcome: 'open', harnesses: ['claude-code'], endpoints: [] },
            { host: 'claude.ai', port: 443, outcome: 'open', harnesses: ['claude-code'], endpoints: [] },
          ],
        },
        elapsedMs: 280,
        at: 1_700_000_001,
      })
    }
    try {
      renderUi(h(ReadyCheckRow, { profile: sampleProfile(), running: true }))
      assert.ok(screen.getByText('Verify isolation and network reachability in one check.'))
      await userClick(screen.getByRole('button', { name: 'Check' }))
      await waitFor(() => assert.ok(screen.getByText('Ready · 0 leaks · 2/2 endpoints')))
      assert.deepEqual(calls, ['work'])
      assert.ok(screen.getByRole('button', { name: 'Re-check' }))
      assert.ok(screen.getByText('Details'))
    } finally {
      api.profileReadyCheck = orig
    }
  })

  it('shows Offline cleanly for Exit::None and Exit verified for non-agent profile', async () => {
    const orig = api.profileReadyCheck
    api.profileReadyCheck = () => Promise.resolve({
      status: 'ready',
      isolation: { state: 'ok', leaks: 0, checks: 20 },
      network: { state: 'offline', reachable: 0, total: 0 },
      elapsedMs: 95,
      at: 1_700_000_002,
    })
    try {
      const offlineProfile = sampleProfile({ exit: 'none', exitView: { kind: 'none', hasPassword: false } })
      const { rerender } = renderUi(h(ReadyCheckRow, { profile: offlineProfile, running: true }))
      await userClick(screen.getByRole('button', { name: 'Check' }))
      await waitFor(() => assert.ok(screen.getByText('Ready · 0 leaks · Offline')))
      assert.equal(screen.queryByText('Details'), null)

      api.profileReadyCheck = () => Promise.resolve({
        status: 'ready',
        isolation: { state: 'ok', leaks: 0, checks: 20 },
        network: { state: 'exitVerified', reachable: 0, total: 0 },
        elapsedMs: 105,
        at: 1_700_000_003,
      })
      rerender(h(ReadyCheckRow, { profile: sampleProfile({ id: 'browser-only', agentsEnabled: false }), running: true }))
      await userClick(screen.getByRole('button', { name: 'Check' }))
      await waitFor(() => assert.ok(screen.getByText('Ready · 0 leaks · Exit verified')))
    } finally {
      api.profileReadyCheck = orig
    }
  })

  it('auto-opens details on endpoint failure and leak failure', async () => {
    const orig = api.profileReadyCheck
    api.profileReadyCheck = () => Promise.resolve({
      status: 'warn',
      isolation: { state: 'ok', leaks: 0, checks: 20 },
      network: {
        state: 'endpoints',
        reachable: 1,
        total: 2,
        hosts: [
          { host: 'claude.ai', port: 443, outcome: 'open', harnesses: ['claude-code'], endpoints: [] },
          { host: 'api.anthropic.com', port: 443, outcome: 'refused', harnesses: ['claude-code'], endpoints: [] },
        ],
      },
      elapsedMs: 310,
      at: 1_700_000_004,
    })
    try {
      const { rerender } = renderUi(h(ReadyCheckRow, { profile: sampleProfile(), running: true }))
      await userClick(screen.getByRole('button', { name: 'Check' }))
      await waitFor(() => assert.ok(screen.getByText('Needs attention · 0 leaks · 1/2 endpoints')))
      assert.ok(screen.getByText('api.anthropic.com'))
      assert.ok(screen.getByText('The proxy refuses'))

      api.profileReadyCheck = () => Promise.resolve({
        status: 'fail',
        isolation: {
          state: 'fail',
          leaks: 1,
          checks: 20,
          findings: [{ kind: 'hostValue', what: 'user', value: 'alice' }],
        },
        network: { state: 'offline', reachable: 0, total: 0 },
        elapsedMs: 180,
        at: 1_700_000_005,
      })
      rerender(h(ReadyCheckRow, { profile: sampleProfile({ id: 'leaky' }), running: true }))
      await userClick(screen.getByRole('button', { name: 'Check' }))
      await waitFor(() => assert.ok(screen.getByText('Failed · 1 leak · Offline')))
      assert.ok(screen.getByText("this computer's user (alice) appears in the machine"))
    } finally {
      api.profileReadyCheck = orig
    }
  })

  it('renders a single unified Ready check row inside OverviewSection', () => {
    renderUi(h(OverviewSection, { profile: sampleProfile({ state: 'stopped' }) }))
    assert.equal(screen.getAllByText('Ready check').length, 1)
    assert.equal(screen.queryByText('Privacy check'), null)
  })

  it('ignores stale resolve/reject after mid-flight profile switch and clears Ready on stop', async () => {
    const orig = api.profileReadyCheck
    let resolveA!: (v: ReadyCheckView) => void
    let rejectB!: (e: Error) => void
    api.profileReadyCheck = id => {
      if (id === 'profile-a') return new Promise<ReadyCheckView>(r => { resolveA = r })
      if (id === 'profile-b') return new Promise<ReadyCheckView>((_, rej) => { rejectB = rej })
      return Promise.resolve({
        status: 'ready',
        isolation: { state: 'ok', leaks: 0, checks: 20 },
        network: { state: 'offline', reachable: 0, total: 0 },
        elapsedMs: 90,
        at: 1_700_000_010,
      })
    }
    try {
      const profileA = sampleProfile({ id: 'profile-a' })
      const profileB = sampleProfile({ id: 'profile-b' })
      const profileC = sampleProfile({ id: 'profile-c' })
      const { rerender } = renderUi(h(ReadyCheckRow, { profile: profileA, running: true }))

      // Start check on A: only 1 "Checking…" label (inside button, no duplicate).
      await userClick(screen.getByRole('button', { name: 'Check' }))
      assert.equal(screen.getAllByText('Checking…').length, 1)

      // Switch to B while A is in flight: B is NOT stuck in checking.
      rerender(h(ReadyCheckRow, { profile: profileB, running: true }))
      const checkBtnB = screen.getByRole('button', { name: 'Check' }) as HTMLButtonElement
      assert.equal(checkBtnB.disabled, false)

      // Late resolution of A must NOT overwrite B.
      resolveA({
        status: 'ready',
        isolation: { state: 'ok', leaks: 0, checks: 20 },
        network: { state: 'offline', reachable: 0, total: 0 },
        elapsedMs: 100,
        at: 1_700_000_011,
      })
      await Promise.resolve()
      await Promise.resolve()
      assert.equal(screen.queryByText('Ready · 0 leaks · Offline'), null)

      // Start check on B, switch to C before B rejects: late rejection of B must NOT interfere with C.
      await userClick(screen.getByRole('button', { name: 'Check' }))
      rerender(h(ReadyCheckRow, { profile: profileC, running: true }))
      rejectB(new Error('stale boom'))
      await Promise.resolve()
      await Promise.resolve()
      assert.equal(screen.queryByText('stale boom'), null)

      // Run check on C to get Ready, then stop C: must immediately show Stopped (not stale Ready).
      await userClick(screen.getByRole('button', { name: 'Check' }))
      await waitFor(() => assert.ok(screen.getByText('Ready · 0 leaks · Offline')))
      rerender(h(ReadyCheckRow, { profile: { ...profileC, state: 'stopped' }, running: false }))
      assert.ok(screen.getByText('Stopped'))
      assert.equal(screen.queryByText('Ready · 0 leaks · Offline'), null)
      assert.ok(screen.getByText('Start the machine to run a ready check.'))
      assert.equal((screen.getByRole('button', { name: 'Check' }) as HTMLButtonElement).disabled, true)
    } finally {
      api.profileReadyCheck = orig
    }
  })
})
