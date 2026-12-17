/* The main Overview's numbers from what the core sends: local days, a stretch
   of use still open counted up to now, the week across profiles, what needs a
   look, and the words they are shown with. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { setLangForTests } from '../src/shared/i18n/index.ts'
import { ru } from '../src/shared/i18n/ru.ts'
import type { DayTotals, Glance, Overview, ProfileSummary } from '../src/shared/api-types.ts'
import {
  activeOn, byRecentUse, dayNumber, dayStart, durationWords, isMachineSort, lastActiveWords, machineNotes, overviewStats, sortMachines, weekDays,
} from '../src/features/profiles/overview-stats.ts'

const NOW = new Date(2026, 11, 10, 15, 0)
const TODAY = dayNumber(NOW)
const now = NOW.getTime() / 1000
const HOUR = 3600

function day(n: number, over: Partial<DayTotals> = {}): DayTotals {
  return { day: n, activeS: 0, sent: 0, received: 0, blocked: 0, ...over }
}

function glance(id: string, over: Partial<Glance> = {}): Glance {
  return { id, days: [], blockedBy: [], harnesses: [], updates: 0, checked: false, leak: false, ...over }
}

function profile(id: string, over: Partial<ProfileSummary> = {}): ProfileSummary {
  return { id, name: id, state: 'stopped', exit: 'none', hardware: { cpu: 'Neoverse-N1', cores: 2, memoryMib: 2048 }, projects: 0, browserCap: 'notInstalled', ...over }
}

describe('overview stats', () => {
  afterEach(() => setLangForTests('en'))

  it('numbers local days as the core does and finds their midnights', () => {
    assert.equal(dayStart(TODAY), new Date(2026, 11, 10).getTime() / 1000)
    assert.equal(dayNumber(new Date(2026, 11, 10, 23, 59)), TODAY)
    assert.equal(dayNumber(new Date(2026, 11, 11, 0, 1)), TODAY + 1)
    assert.deepEqual(weekDays(TODAY), [TODAY - 6, TODAY - 5, TODAY - 4, TODAY - 3, TODAY - 2, TODAY - 1, TODAY])
  })

  it('an open stretch of use counts up to now, split at midnight', () => {
    const g = glance('a', { days: [day(TODAY, { activeS: 600 })], busySince: dayStart(TODAY) - HOUR })
    assert.equal(activeOn(g, TODAY, now), 600 + 15 * HOUR)
    assert.equal(activeOn(g, TODAY - 1, now), HOUR)
    assert.equal(activeOn(glance('b'), TODAY, now), 0)
  })

  it('sums the week across profiles and names the busiest, the most blocked and the leaks', () => {
    const o: Overview = {
      profiles: [
        glance('a', {
          days: [day(TODAY - 8, { activeS: 99 * HOUR, blocked: 99 }), day(TODAY - 1, { activeS: 2 * HOUR, blocked: 4 }),
            day(TODAY, { activeS: HOUR, blocked: 3, sent: 10, received: 20 })],
          blockedBy: [{ name: 'Claude Code', count: 5 }, { name: 'ads.example', count: 2 }],
          checked: true,
        }),
        glance('b', {
          days: [day(TODAY, { activeS: 30 * 60, blocked: 1 })],
          blockedBy: [{ name: 'ads.example', count: 4 }, { name: 'Codex', count: 1 }, { name: 'x.example', count: 1 }],
          checked: true,
          leak: true,
        }),
      ],
      disk: { profiles: 0, images: 0 },
    }
    const s = overviewStats(o, TODAY, now)
    assert.equal(s.today, HOUR + 30 * 60)
    assert.equal(s.week, 3 * HOUR + 30 * 60, 'a day before the week is not in it')
    assert.equal(s.byDay.length, 7)
    assert.deepEqual(s.mostActive, { id: 'a', seconds: 3 * HOUR })
    assert.equal(s.blockedToday, 4)
    assert.equal(s.blockedWeek, 8)
    assert.deepEqual(s.mostBlocked, { name: 'ads.example', count: 6 })
    assert.deepEqual(s.leaks, ['b'])
    assert.equal(s.checked, true)
    assert.deepEqual(s.trafficToday, { a: 30, b: 0 })
  })

  it('a fresh install has nothing busiest', () => {
    const s = overviewStats({ profiles: [glance('a')], disk: { profiles: 0, images: 0 } }, TODAY, now)
    assert.equal(s.mostActive, null)
    assert.equal(s.mostBlocked, null)
    assert.equal(s.week, 0)
  })

  it('notes what a machine needs: an older image while running, updates, a stop while unused, a dead exit, a leak', () => {
    assert.deepEqual(machineNotes(profile('a', { state: 'running', imageOlder: true, exitDown: 'refused' }), glance('a', { updates: 2, leak: true })), [
      { kind: 'behind' }, { kind: 'updates', count: 2 }, { kind: 'exitDown', why: 'refused' }, { kind: 'leak' },
    ])
    assert.deepEqual(machineNotes(profile('b', { imageOlder: true, exitDown: 'refused' }), glance('b')), [], 'a stopped machine has no old image or exit to mind')
    assert.deepEqual(machineNotes(profile('c', { stoppedIdle: true }), undefined), [{ kind: 'autoStopped', reason: 'idle' }])
    assert.deepEqual(
      machineNotes(profile('e', { stopReason: 'lowBattery', stopBatteryPercent: 15 }), undefined),
      [{ kind: 'autoStopped', reason: 'lowBattery', batteryPercent: 15 }],
    )
    assert.deepEqual(
      machineNotes(profile('d', { state: 'running', agentsEnabled: false, imageOlder: true }), glance('d', { updates: 2, leak: true })),
      [{ kind: 'behind' }, { kind: 'leak' }],
      'harness updates stay hidden when AI agents module is disabled',
    )
  })

  it('orders the profiles by their last use: in use now, running, latest, never used', () => {
    const o: Overview = {
      profiles: [glance('old', { lastUsed: now - 9 * HOUR }), glance('busy', { busySince: now - 60 }), glance('new', { lastUsed: now - HOUR })],
      disk: { profiles: 0, images: 0 },
    }
    const order = byRecentUse([profile('never'), profile('old'), profile('up', { state: 'running' }), profile('new'), profile('busy')], o)
    assert.deepEqual(order.map(p => p.id), ['busy', 'up', 'new', 'old', 'never'])
  })

  it('sorts machines by activity, name, or running first', () => {
    const o: Overview = {
      profiles: [glance('zeta', { lastUsed: now - 60 }), glance('alpha', { lastUsed: now - 9 * HOUR })],
      disk: { profiles: 0, images: 0 },
    }
    const list = [
      profile('zeta', { name: 'Zeta', state: 'stopped' }),
      profile('beta', { name: 'Beta', state: 'running' }),
      profile('alpha', { name: 'Alpha', state: 'stopped' }),
      profile('gamma', { name: 'Gamma', state: 'running' }),
    ]
    assert.deepEqual(sortMachines(list, o, 'activity').map(p => p.id), ['beta', 'gamma', 'zeta', 'alpha'])
    assert.deepEqual(sortMachines(list, o, 'name').map(p => p.id), ['alpha', 'beta', 'gamma', 'zeta'])
    assert.deepEqual(sortMachines(list, o, 'running').map(p => p.id), ['beta', 'gamma', 'alpha', 'zeta'])
    assert.equal(isMachineSort('activity'), true)
    assert.equal(isMachineSort('name'), true)
    assert.equal(isMachineSort('running'), true)
    assert.equal(isMachineSort('other'), false)
  })

  it('words times in either language', () => {
    assert.equal(durationWords(0), '0 min')
    assert.equal(durationWords(3 * HOUR + 20 * 60), '3 h 20 min')
    assert.equal(lastActiveWords(glance('a', { busySince: now - 60 }), now), 'In use now')
    assert.equal(lastActiveWords(glance('a', { lastUsed: now - 2 * HOUR }), now), '2 h ago')
    assert.equal(lastActiveWords(glance('a'), now), 'Not used yet')
    setLangForTests('ru', ru)
    assert.equal(durationWords(3 * HOUR + 20 * 60), '3 ч 20 мин')
    assert.equal(lastActiveWords(glance('a', { lastUsed: now - 3 * 24 * HOUR }), now), '3 д назад')
  })
})
