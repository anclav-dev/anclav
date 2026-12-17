/* Host resource pressure store, dismissal semantics, visibility-aware polling,
   and expanded/folded sidebar UI (`SidebarHostPressure`, `SidebarHostPressureRailButton`). */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { SidebarHostPressure, SidebarHostPressureRailButton } from '../src/app/SidebarHostPressure.tsx'
import { api, type HostPressure, type ProfileSummary } from '../src/shared/api.ts'
import {
  activeSevereKinds,
  dismissPressure,
  readDismissals,
  refreshHostPressure,
  resetHostPressureForTest,
  startHostPressureMonitor,
  stopHostPressureMonitor,
  tomorrowMorningMs,
} from '../src/shared/host-pressure.ts'
import { refreshProfiles } from '../src/shared/profiles-store.ts'
import { STORAGE_KEYS, type StorageLike } from '../src/shared/storage.ts'

const saved = {
  hostPressure: api.hostPressure,
  stopMachine: api.stopMachine,
  listProfiles: api.listProfiles,
  onProfiles: api.onProfiles,
  onMachineError: api.onMachineError,
  setInterval: window.setInterval,
  clearInterval: window.clearInterval,
}

function makeMemoryStorage(): StorageLike & { map: Map<string, string> } {
  const map = new Map<string, string>()
  return {
    map,
    getItem: key => map.get(key) ?? null,
    setItem: (key, value) => { map.set(key, value) },
    removeItem: key => { map.delete(key) },
  }
}

function makeProfile(id: string, name: string, state: ProfileSummary['state']): ProfileSummary {
  return {
    id, name, state, exit: 'none',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    projects: 0, browserCap: 'ready', location: 'local',
  }
}

const CALM: HostPressure = {
  memory: 'none',
  cpu: 'none',
  disk: 'none',
  heaviestProfiles: [],
  severeSince: {},
}

const SEVERE_MEM: HostPressure = {
  memory: 'severe',
  cpu: 'none',
  disk: 'none',
  memoryShare: { cause: 'mixed', machinesPercent: 46 },
  heaviestProfiles: [
    { id: 'alpha', name: 'Alpha\u202EWorker', memoryBytes: Math.round(3.6 * 1024 ** 3), cpuPercent: 84.4 },
    { id: 'beta', name: 'Beta Build', memoryBytes: 2_100_000_000, cpuPercent: 22.1 },
    { id: 'gamma', name: 'Gamma Box', memoryBytes: Math.round(1.2 * 1024 ** 3) },
    { id: 'delta', name: 'Delta Ignored', memoryBytes: 500_000_000, cpuPercent: 5 },
  ],
  severeSince: { memory: 1_700_000_000_000 },
}

afterEach(() => {
  resetHostPressureForTest(undefined, makeMemoryStorage())
  Object.assign(api, {
    hostPressure: saved.hostPressure,
    stopMachine: saved.stopMachine,
    listProfiles: saved.listProfiles,
    onProfiles: saved.onProfiles,
    onMachineError: saved.onMachineError,
  })
  window.setInterval = saved.setInterval
  window.clearInterval = saved.clearInterval
  Object.defineProperty(document, 'hidden', { configurable: true, get: () => false })
  document.body.innerHTML = ''
})

describe('host-pressure dismissal model', () => {
  it('dismisses untilClear for the current episode and resurfaces on a new severeSince', () => {
    const store = makeMemoryStorage()
    const now = 1_700_000_050_000
    resetHostPressureForTest({ pressure: SEVERE_MEM, dismissals: [], nowMs: now }, store)

    assert.deepEqual(activeSevereKinds(SEVERE_MEM, [], now), ['memory'])

    const entries = dismissPressure(['memory'], SEVERE_MEM, 'untilClear', now, store)
    assert.deepEqual(entries, [{ kind: 'memory', since: 1_700_000_000_000, until: null }])
    assert.deepEqual(readDismissals(store), entries)
    assert.ok(store.map.has(STORAGE_KEYS.hostPressureDismissed.name))

    assert.deepEqual(activeSevereKinds(SEVERE_MEM, entries, now + 60_000), [])

    const nextEpisode: HostPressure = { ...SEVERE_MEM, severeSince: { memory: 1_700_000_900_000 } }
    assert.deepEqual(activeSevereKinds(nextEpisode, entries, now + 900_000), ['memory'])
  })

  it('falls back to 1 hour on untilClear when severeSince is missing', () => {
    const store = makeMemoryStorage()
    const now = 1_700_000_000_000
    const noSince: HostPressure = { ...SEVERE_MEM, severeSince: {} }
    resetHostPressureForTest({ pressure: noSince, dismissals: [], nowMs: now }, store)

    const entries = dismissPressure(['memory'], noSince, 'untilClear', now, store)
    assert.deepEqual(entries, [{ kind: 'memory', since: null, until: now + 3_600_000 }])
    assert.deepEqual(activeSevereKinds(noSince, entries, now + 3_599_999), [])
    assert.deepEqual(activeSevereKinds(noSince, entries, now + 3_600_000), ['memory'])
  })

  it('supports 1-hour and until-tomorrow (09:00 local) timed dismissals', () => {
    const store = makeMemoryStorage()
    const now = new Date(2026, 11, 15, 14, 30, 0, 0).getTime()
    const multi: HostPressure = {
      ...SEVERE_MEM,
      cpu: 'severe',
      severeSince: { memory: now - 10_000, cpu: now - 5_000 },
    }
    resetHostPressureForTest({ pressure: multi, dismissals: [], nowMs: now }, store)

    const hourEntries = dismissPressure(['memory'], multi, 'hour', now, store)
    assert.deepEqual(activeSevereKinds(multi, hourEntries, now + 1_800_000), ['cpu'])
    assert.deepEqual(activeSevereKinds(multi, hourEntries, now + 3_600_000), ['memory', 'cpu'])

    const tomorrowEntries = dismissPressure(['memory', 'cpu'], multi, 'tomorrow', now, store)
    const expectedMorning = new Date(2026, 11, 16, 9, 0, 0, 0).getTime()
    assert.equal(tomorrowMorningMs(now), expectedMorning)
    assert.deepEqual(activeSevereKinds(multi, tomorrowEntries, expectedMorning - 1), [])
    assert.deepEqual(activeSevereKinds(multi, tomorrowEntries, expectedMorning), ['memory', 'cpu'])
  })

  it('rejects corrupted JSON and malformed dismissal entries and prunes stale episode entries on refresh', async () => {
    const store = makeMemoryStorage()
    store.setItem(STORAGE_KEYS.hostPressureDismissed.name, '{broken json')
    assert.deepEqual(readDismissals(store), [])

    store.setItem(STORAGE_KEYS.hostPressureDismissed.name, JSON.stringify([
      { kind: 'memory', since: null, until: null },
      { kind: 'cpu', since: 100, until: 200 },
      { kind: 'bogus', since: 100, until: null },
      { kind: 'disk', since: 500, until: null, extra: 'ignored' },
      { kind: 'memory', since: null, until: 9_999_999_999_999 },
    ]))
    assert.deepEqual(readDismissals(store), [
      { kind: 'disk', since: 500, until: null },
      { kind: 'memory', since: null, until: 9_999_999_999_999 },
    ])

    // Even if passed directly, `{ since: null, until: null }` never suppresses pressure.
    const noSince: HostPressure = { ...SEVERE_MEM, severeSince: {} }
    assert.deepEqual(activeSevereKinds(noSince, [{ kind: 'memory', since: null, until: null }], 1_000), ['memory'])

    // Refreshing calm pressure prunes stale `until === null` entries from storage.
    resetHostPressureForTest({
      pressure: SEVERE_MEM,
      dismissals: [{ kind: 'memory', since: 1_700_000_000_000, until: null }],
    }, store)
    api.hostPressure = async () => CALM
    await refreshHostPressure()
    assert.deepEqual(readDismissals(store), [])
  })
})

describe('host-pressure visibility-aware polling', () => {
  it('pauses setInterval when hidden, refreshes on visibilitychange, and ignores late responses after stop', async () => {
    const liveIntervals = new Set<number>()
    window.setInterval = ((fn: TimerHandler, ms?: number, ...args: unknown[]) => {
      const id = saved.setInterval(fn, ms, ...args)
      liveIntervals.add(id)
      return id
    }) as typeof window.setInterval
    window.clearInterval = ((id?: number) => {
      if (id !== undefined) liveIntervals.delete(id)
      saved.clearInterval(id)
    }) as typeof window.clearInterval

    let hidden = true
    Object.defineProperty(document, 'hidden', { configurable: true, get: () => hidden })

    let polls = 0
    let resolveLate: ((p: HostPressure) => void) | null = null
    const stop = startHostPressureMonitor({
      fetchFn: () => {
        polls += 1
        if (polls === 1) return Promise.resolve(SEVERE_MEM)
        return new Promise<HostPressure>(r => { resolveLate = r })
      },
      intervalMs: 15_000,
      storage: makeMemoryStorage(),
    })

    await Promise.resolve()
    assert.equal(polls, 0, 'zero polling when starting while document is hidden')
    assert.equal(liveIntervals.size, 0, 'no interval while hidden')

    hidden = false
    await act(async () => {
      document.dispatchEvent(new Event('visibilitychange'))
      await Promise.resolve()
    })
    assert.equal(polls, 1, 'refreshes immediately on becoming visible')
    assert.equal(liveIntervals.size, 1, 'starts 15s polling interval when visible')

    hidden = true
    await act(async () => { document.dispatchEvent(new Event('visibilitychange')) })
    assert.equal(liveIntervals.size, 0, 'pauses interval when document becomes hidden')

    // Start a second fetch, stop monitor before it resolves -> late resolution must be dropped.
    void refreshHostPressure()
    stop()
    stopHostPressureMonitor()
    assert.ok(resolveLate)
    ;(resolveLate as (p: HostPressure) => void)(CALM)
    await Promise.resolve()
  })
})

describe('SidebarHostPressure (expanded sidebar)', () => {
  it('stays hidden when calm and renders severe notice, top 3 heaviest profiles, Stop, and dismiss', async () => {
    const store = makeMemoryStorage()
    api.listProfiles = async () => [
      makeProfile('alpha', 'Alpha\u202EWorker', 'running'),
      makeProfile('beta', 'Beta Build', 'running'),
      makeProfile('gamma', 'Gamma Box', 'running'),
      makeProfile('delta', 'Delta Ignored', 'running'),
    ]
    await act(async () => { refreshProfiles(); await Promise.resolve() })

    resetHostPressureForTest({ pressure: CALM, dismissals: [] }, store)
    const empty = renderUi(h(SidebarHostPressure))
    assert.equal(empty.container.textContent, '')
    empty.unmount()

    const stopped: string[] = []
    const selected: string[] = []
    api.stopMachine = async id => { stopped.push(id) }
    api.hostPressure = async () => SEVERE_MEM

    resetHostPressureForTest({ pressure: SEVERE_MEM, dismissals: [] }, store)
    renderUi(h(SidebarHostPressure, { onSelectProfile: id => { selected.push(id) } }))

    await userClick(screen.getByRole('button', { name: 'High memory usage' }))
    await waitFor(() => assert.ok(screen.getByText(/Memory is taken both by anclav machines \(46% of it\)/)))

    const alphaBtn = screen.getByRole('button', { name: /Alpha/ })
    assert.ok(!alphaBtn.textContent?.includes('\u202E'), 'VisibleText must strip bidi controls')
    assert.ok(screen.getByText('Beta Build'))
    assert.ok(screen.getByText('Gamma Box'))
    assert.equal(screen.queryByText('Delta Ignored'), null, 'caps list at top 3 heaviest profiles')
    assert.ok(screen.getByText('3.6 GB of memory · processor 84%'))

    const stopButtons = screen.getAllByRole('button', { name: 'Stop' })
    assert.equal(stopButtons.length, 3)
    await userClick(stopButtons[0])
    await waitFor(() => assert.deepEqual(stopped, ['alpha']))

    await userClick(alphaBtn)
    assert.deepEqual(selected, ['alpha'])

    await userClick(screen.getByRole('button', { name: 'High memory usage' }))
    await userClick(await screen.findByRole('button', { name: 'For 1 hour' }))
    await waitFor(() => assert.equal(screen.queryByRole('button', { name: 'High memory usage' }), null))
  })

  it('tracks live stopping/stopped profile states, refreshes on stop, and shows error toast on stop failure', async () => {
    const store = makeMemoryStorage()
    let liveList: ProfileSummary[] = [
      makeProfile('alpha', 'Alpha Worker', 'stopping'),
      makeProfile('beta', 'Beta Build', 'running'),
    ]
    let pressureCalls = 0
    api.listProfiles = async () => liveList
    api.hostPressure = async () => { pressureCalls += 1; return SEVERE_MEM }
    api.stopMachine = async () => { throw new Error('Stop refused by host') }

    await act(async () => { refreshProfiles(); await Promise.resolve() })
    resetHostPressureForTest({ pressure: SEVERE_MEM, dismissals: [] }, store)
    renderUi(h(SidebarHostPressure))

    await userClick(screen.getByRole('button', { name: 'High memory usage' }))
    await waitFor(() => assert.ok(screen.getByText('Beta Build')))

    // Alpha is live-stopping -> Stop button is disabled with inline spinner.
    await waitFor(() => {
      const buttons = screen.getAllByRole('button', { name: 'Stop' }) as HTMLButtonElement[]
      assert.equal(buttons[0].disabled, true, 'stopping profile row keeps Stop disabled')
      assert.ok(buttons[0].querySelector('svg'), 'stopping profile row shows inline spinner')
      assert.equal(buttons[1].disabled, false)
    })

    // Clicking Stop on Beta when stopMachine fails surfaces showError toast.
    await userClick(screen.getAllByRole('button', { name: 'Stop' })[1])
    assert.ok(await screen.findByText('Stop refused by host'))

    // Transitioning Alpha from stopping -> stopped removes it immediately and triggers onRefresh.
    const callsBefore = pressureCalls
    liveList = [
      makeProfile('alpha', 'Alpha Worker', 'stopped'),
      makeProfile('beta', 'Beta Build', 'running'),
    ]
    await act(async () => { refreshProfiles(); await Promise.resolve() })
    await waitFor(() => assert.equal(screen.queryByText(/Alpha/), null))
    await waitFor(() => assert.ok(pressureCalls > callsBefore, 'stopped transition calls onRefresh'))
  })

  it('shows disk free space, supports Dismiss notice quick-dismiss, and resets popover open across episodes', async () => {
    const store = makeMemoryStorage()
    const diskSevere: HostPressure = {
      memory: 'none',
      cpu: 'none',
      disk: 'severe',
      diskFreeBytes: 3_800_000_000,
      heaviestProfiles: [],
      severeSince: { disk: 1_700_000_000_000 },
    }
    resetHostPressureForTest({ pressure: diskSevere, dismissals: [] }, store)
    renderUi(h(SidebarHostPressure))

    // Open popover, clear pressure, then return with new episode -> popover starts closed (no state leak).
    await userClick(screen.getByRole('button', { name: 'Low disk space' }))
    await waitFor(() => assert.ok(screen.getByText(/3\.8 GB/)))
    await act(async () => { resetHostPressureForTest({ pressure: CALM, dismissals: [] }, store) })
    const nextDisk: HostPressure = { ...diskSevere, severeSince: { disk: 1_700_001_000_000 } }
    await act(async () => { resetHostPressureForTest({ pressure: nextDisk, dismissals: [] }, store) })
    assert.equal(screen.queryByText(/3\.8 GB/), null, 'popover resets closed on next episode')

    // Quick-dismiss × button uses Dismiss notice label and dismisses directly.
    await userClick(screen.getByRole('button', { name: 'Dismiss notice' }))
    await waitFor(() => assert.equal(screen.queryByRole('button', { name: 'Low disk space' }), null))
  })
})

describe('SidebarHostPressureRailButton (folded 56 px rail)', () => {
  it('renders badged rail icon and opens the same popover with profile Stop and dismissal actions', async () => {
    const store = makeMemoryStorage()
    const stopped: string[] = []
    api.listProfiles = async () => [
      makeProfile('alpha', 'Alpha Worker', 'running'),
      makeProfile('beta', 'Beta Build', 'running'),
    ]
    await act(async () => { refreshProfiles(); await Promise.resolve() })
    api.stopMachine = async id => { stopped.push(id) }
    api.hostPressure = async () => SEVERE_MEM

    resetHostPressureForTest({ pressure: SEVERE_MEM, dismissals: [] }, store)
    const ui = renderUi(h(SidebarHostPressureRailButton))

    const railBtn = ui.container.querySelector('[data-sidebar-host-pressure-rail]') as HTMLButtonElement | null
    assert.ok(railBtn, 'renders rail trigger button')
    assert.equal(railBtn.getAttribute('aria-label'), 'High memory usage')
    assert.ok(railBtn.querySelector('[data-slot="dot"]'), 'renders attention corner dot badge')

    await userClick(railBtn)
    await waitFor(() => assert.ok(screen.getByText('Beta Build')))
    const stopButtons = screen.getAllByRole('button', { name: 'Stop' })
    await userClick(stopButtons[1])
    await waitFor(() => assert.deepEqual(stopped, ['beta']))

    await userClick(screen.getByRole('button', { name: 'Until tomorrow' }))
    await waitFor(() => assert.equal(ui.container.querySelector('[data-sidebar-host-pressure-rail]'), null))
  })
})
