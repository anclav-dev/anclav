/* Smart idle UI tests (ADR 0033 Stage 1E):
   - `IdleGraceBanner`: zero timers when nothing is in grace, live countdown +
     `+30 min` / `Keep awake` actions during grace, Direct VPS ignored, clean
     non-collision with `StarPrompt`.
   - `IdleStatusCard` & `SystemSection`: live status, `Keep awake` toggle,
     inline `+30 min` during grace, stopped state with 0 timers, and quiet
     Direct VPS note.
   - `TrayWindow`: compact idle chips (`18m`, `Keep awake`, amber `42s`) on
     running microVMs and none on Direct VPS. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { IdleGraceBanner } from '../src/app/IdleGraceBanner.tsx'
import { isCalmMoment, setStarPromptVisible } from '../src/app/star-prompt-model.ts'
import { IdleStatusCard } from '../src/features/profile/IdleStatusCard.tsx'
import { SystemSection } from '../src/features/profile/SystemSection.tsx'
import { TrayWindow } from '../src/features/tray/TrayWindow.tsx'
import { api, type ProfileDetail, type ProfileSummary } from '../src/shared/api.ts'
import { selectGraceProfiles } from '../src/shared/idle-status.ts'
import { refreshProfiles } from '../src/shared/profiles-store.ts'

const saved = {
  listProfiles: api.listProfiles,
  onProfiles: api.onProfiles,
  onMachineError: api.onMachineError,
  setProfileKeepAwake: api.setProfileKeepAwake,
  snoozeProfileIdle: api.snoozeProfileIdle,
  listServers: api.listServers,
  usage: api.usage,
  trayFit: api.trayFit,
  setInterval: window.setInterval,
  clearInterval: window.clearInterval,
  hasFocus: document.hasFocus,
}

afterEach(() => {
  Object.assign(api, {
    listProfiles: saved.listProfiles,
    onProfiles: saved.onProfiles,
    onMachineError: saved.onMachineError,
    setProfileKeepAwake: saved.setProfileKeepAwake,
    snoozeProfileIdle: saved.snoozeProfileIdle,
    listServers: saved.listServers,
    usage: saved.usage,
    trayFit: saved.trayFit,
  })
  window.setInterval = saved.setInterval
  window.clearInterval = saved.clearInterval
  document.hasFocus = saved.hasFocus
  Object.defineProperty(document, 'hidden', { configurable: true, get: () => false })
  setStarPromptVisible(false)
  document.body.innerHTML = ''
})

function makeSummary(overrides: Partial<ProfileSummary> = {}): ProfileSummary {
  return {
    id: 'idle-test-vm',
    name: 'Idle VM',
    state: 'running',
    exit: 'none',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    projects: 0,
    browserCap: 'ready',
    location: 'local',
    runtimeMode: 'micro_vm',
    keepAwake: false,
    ...overrides,
  }
}

async function makeDetail(overrides: Partial<ProfileDetail> = {}): Promise<ProfileDetail> {
  const base = await api.getProfile('scratch')
  return {
    ...base,
    id: 'idle-detail-vm',
    name: 'Detail VM',
    state: 'running',
    runtimeMode: 'micro_vm',
    keepAwake: false,
    idle: undefined,
    ...overrides,
  }
}

describe('IdleGraceBanner', () => {
  it('filters only running non-DirectHost grace profiles sorted by soonest stopAtS', () => {
    const list = [
      makeSummary({ id: 'b', state: 'running', idle: { state: 'grace', stopAtS: 200 } }),
      makeSummary({ id: 'a', state: 'running', idle: { state: 'grace', stopAtS: 100 } }),
      makeSummary({ id: 'stopped-grace', state: 'stopped', idle: { state: 'grace', stopAtS: 50 } }),
      makeSummary({ id: 'direct-grace', state: 'running', runtimeMode: 'direct_host', idle: { state: 'grace', stopAtS: 10 } }),
      makeSummary({ id: 'normal-idle', state: 'running', idle: { state: 'idle', stopAtS: 90 } }),
    ]
    assert.deepEqual(selectGraceProfiles(list).map(p => p.id), ['a', 'b'])
  })

  it('runs zero intervals when no profile is in grace, and wires +30 min & Keep awake during grace', async () => {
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

    const nowS = Math.floor(Date.now() / 1000)
    let current: ProfileSummary[] = [
      makeSummary({ id: 'calm-vm', name: 'Calm VM', idle: { state: 'idle', stopAtS: nowS + 18 * 60 } }),
    ]
    const snoozes: Array<[string, number]> = []
    const wakes: Array<[string, boolean]> = []
    api.listProfiles = async () => current
    api.onProfiles = () => () => {}
    api.onMachineError = () => () => {}
    api.snoozeProfileIdle = async (id, mins) => { snoozes.push([id, mins]) }
    api.setProfileKeepAwake = async (id, keepAwake) => {
      wakes.push([id, keepAwake])
      return { ...(await makeDetail({ id, keepAwake })), idle: { state: 'keep_awake' } }
    }

    const view = renderUi(h(IdleGraceBanner))
    await act(async () => { refreshProfiles(); await Promise.resolve() })
    assert.equal(screen.queryByRole('region', { name: 'Auto-stop warning' }), null)
    assert.equal(liveIntervals.size, 0, 'zero timers when nothing is in grace')

    // Transition into grace -> mounts card, blocks StarPrompt calm moment, starts 1s timer.
    current = [
      makeSummary({ id: 'grace-vm', name: 'Agent Worker', idle: { state: 'grace', stopAtS: nowS + 42 } }),
    ]
    await act(async () => { refreshProfiles(); await Promise.resolve() })

    assert.ok(await screen.findByRole('region', { name: 'Auto-stop warning' }))
    assert.ok(screen.getByText('Agent Worker'))
    assert.ok(screen.getByText(/Stopping in \d+s/))
    assert.equal(liveIntervals.size, 1, 'starts 1s grace countdown timer')
    document.hasFocus = () => true
    assert.equal(isCalmMoment(document), false, 'StarPrompt yields while grace banner is visible')

    await userClick(screen.getByRole('button', { name: '+30 min' }))
    await waitFor(() => assert.deepEqual(snoozes, [['grace-vm', 30]]))

    await userClick(screen.getByRole('button', { name: 'Keep awake' }))
    await waitFor(() => assert.deepEqual(wakes, [['grace-vm', true]]))

    // Leaving grace clears the timer completely.
    current = [
      makeSummary({ id: 'grace-vm', name: 'Agent Worker', keepAwake: true, idle: { state: 'keep_awake' } }),
    ]
    await act(async () => { refreshProfiles(); await Promise.resolve() })
    assert.equal(screen.queryByRole('region', { name: 'Auto-stop warning' }), null)
    assert.equal(liveIntervals.size, 0, 'clears timer when grace ends')
    view.unmount()
  })

  it('pauses countdown setInterval when document.hidden is true, resumes on visibilitychange, and lifts reactively above StarPrompt', async () => {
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

    let hidden = false
    Object.defineProperty(document, 'hidden', { configurable: true, get: () => hidden })

    const nowS = Math.floor(Date.now() / 1000)
    api.listProfiles = async () => [
      makeSummary({ id: 'vis-vm', name: 'Visibility VM', idle: { state: 'grace', stopAtS: nowS + 40 } }),
    ]
    api.onProfiles = () => () => {}
    api.onMachineError = () => () => {}

    const view = renderUi(h(IdleGraceBanner))
    await act(async () => { refreshProfiles(); await Promise.resolve() })

    const banner = await screen.findByRole('region', { name: 'Auto-stop warning' })
    assert.equal(liveIntervals.size, 1, 'interval active while document is visible')
    assert.ok(banner.className.includes('bottom-4'))

    // Reactive StarPrompt stacking without DOM polling.
    await act(async () => { setStarPromptVisible(true) })
    assert.ok(banner.className.includes('bottom-44'))
    await act(async () => { setStarPromptVisible(false) })
    assert.ok(banner.className.includes('bottom-4'))

    // Hiding the document pauses the interval immediately.
    hidden = true
    await act(async () => { document.dispatchEvent(new Event('visibilitychange')) })
    assert.equal(liveIntervals.size, 0, 'interval pauses while document.hidden is true')

    // Returning to visible resumes the interval immediately.
    hidden = false
    await act(async () => { document.dispatchEvent(new Event('visibilitychange')) })
    assert.equal(liveIntervals.size, 1, 'interval resumes when document becomes visible again')

    view.unmount()
    assert.equal(liveIntervals.size, 0)
  })
})

describe('IdleStatusCard & SystemSection', () => {
  it('shows live grace countdown with inline +30 min and toggles Keep awake for microVMs', async () => {
    const nowS = Math.floor(Date.now() / 1000)
    const calls: string[] = []
    let latest: ProfileDetail | null = null
    const base = await makeDetail({
      id: 'card-vm',
      state: 'running',
      idle: { state: 'grace', stopAtS: nowS + 45 },
      keepAwake: false,
    })

    api.listProfiles = async () => []
    api.snoozeProfileIdle = async (id, mins) => { calls.push(`snooze:${id}:${mins}`) }
    api.setProfileKeepAwake = async (id, keepAwake) => {
      calls.push(`keepAwake:${id}:${keepAwake}`)
      return { ...base, keepAwake, idle: keepAwake ? { state: 'keep_awake' } : base.idle }
    }

    const ui = renderUi(h(IdleStatusCard, { profile: base, onChange: next => { latest = next } }))
    assert.ok(screen.getByText(/Stopping in \d+s/))
    await userClick(screen.getByRole('button', { name: '+30 min' }))
    await waitFor(() => assert.ok(calls.includes('snooze:card-vm:30')))

    await userClick(screen.getByRole('switch', { name: 'Keep awake' }))
    await waitFor(() => assert.ok(calls.includes('keepAwake:card-vm:true')))
    assert.equal((latest as ProfileDetail | null)?.keepAwake, true)
    ui.unmount()
  })

  it('shows quiet 1-line note on Direct VPS profiles instead of Keep awake toggle', async () => {
    api.listServers = async () => []
    const direct = await makeDetail({
      id: 'direct-vm',
      location: 'server',
      serverName: 'hetzner-vps',
      runtimeMode: 'direct_host',
    })
    const ui = renderUi(h(SystemSection, { profile: direct, onChange: () => {} }))
    assert.ok(screen.getByText('Automatic stop does not apply to Direct VPS machines.'))
    assert.equal(screen.queryByRole('switch', { name: 'Keep awake' }), null)
    ui.unmount()
  })
})

describe('TrayWindow idle badges', () => {
  it('shows compact idle chips for running microVMs and omits them for Direct VPS', async () => {
    const nowS = Math.floor(Date.now() / 1000)
    api.listProfiles = async () => [
      makeSummary({ id: 't-idle', name: 'Alpha', idle: { state: 'idle', stopAtS: nowS + 18 * 60 } }),
      makeSummary({ id: 't-grace', name: 'Beta', idle: { state: 'grace', stopAtS: nowS + 42 } }),
      makeSummary({ id: 't-wake', name: 'Gamma', keepAwake: true, idle: { state: 'keep_awake' } }),
      makeSummary({ id: 't-direct', name: 'VPS', runtimeMode: 'direct_host', idle: { state: 'grace', stopAtS: nowS + 20 } }),
    ]
    api.onProfiles = () => () => {}
    api.onMachineError = () => () => {}
    api.usage = async () => ({
      app: { cpu: 1, memory: 64 * 1024 * 1024 },
      total: { cpu: 5, memory: 512 * 1024 * 1024 },
      machines: {},
    })
    api.trayFit = async () => {}

    const ui = renderUi(h(TrayWindow))
    await act(async () => { refreshProfiles(); await Promise.resolve() })

    assert.ok(await screen.findByText('18m'))
    assert.ok(screen.getByText('Keep awake'))
    assert.ok(screen.getByText(/\d+s/))
    const graceBadges = ui.container.querySelectorAll('[data-tray-idle="grace"]')
    assert.equal(graceBadges.length, 1, 'only microVM grace row displays grace badge, not Direct VPS')
    assert.ok(graceBadges[0].className.includes('text-warning-foreground'))
    ui.unmount()
  })
})
