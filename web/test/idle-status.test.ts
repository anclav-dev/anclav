/* Unit tests for `web/src/shared/idle-status.ts`: countdown math, formatting,
   every `IdleState` and `IdleReason` label, tray chip rules, and localization. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import type { IdleReason } from '../src/shared/api-types.ts'
import { setLangForTests } from '../src/shared/i18n/index.ts'
import { ja } from '../src/shared/i18n/ja.ts'
import { ru } from '../src/shared/i18n/ru.ts'
import { zh } from '../src/shared/i18n/zh.ts'
import {
  describeIdleReason, describeIdleStatus, formatCountdown, formatTrayIdleBadge, secondsRemaining,
} from '../src/shared/idle-status.ts'

describe('idle-status helpers', () => {
  afterEach(() => setLangForTests('en'))

  it('computes secondsRemaining safely and clamps past deadlines to 0', () => {
    assert.equal(secondsRemaining(undefined, 1_000_000), null)
    assert.equal(secondsRemaining(Number.NaN, 1_000_000), null)
    assert.equal(secondsRemaining(1000, 1_000_000), 0)
    assert.equal(secondsRemaining(995, 1_000_000), 0)
    assert.equal(secondsRemaining(1042, 1_000_000), 42)
    assert.equal(secondsRemaining(1042, 1_000_100), 42)
  })

  it('formats countdowns across seconds, coarse <1m, minutes, and hours', () => {
    assert.equal(formatCountdown(-5), '0s')
    assert.equal(formatCountdown(0), '0s')
    assert.equal(formatCountdown(45), '45s')
    assert.equal(formatCountdown(45, { coarse: true }), '<1m')
    assert.equal(formatCountdown(0, { coarse: true }), '<1m')
    assert.equal(formatCountdown(60), '1m')
    assert.equal(formatCountdown(18 * 60), '18m')
    assert.equal(formatCountdown(59 * 60 + 59), '59m')
    assert.equal(formatCountdown(3600), '1h')
    assert.equal(formatCountdown(3600 + 12 * 60), '1h 12m')
  })

  it('describes every IdleReason clearly', () => {
    const cases: Array<[IdleReason, string]> = [
      ['network', 'network traffic'],
      ['cpu', 'CPU load'],
      ['ssh', 'SSH activity'],
      ['terminal', 'terminal input'],
      ['browser', 'browser activity'],
      ['sync', 'file sync'],
      ['install', 'installing'],
      ['port_forward', 'port traffic'],
      ['host_build', 'bridge to this computer'],
      ['snooze', 'snoozed'],
    ]
    for (const [reason, expected] of cases) {
      assert.equal(describeIdleReason(reason), expected)
    }
    assert.equal(describeIdleReason('cpu', 24), 'CPU 24%')
  })

  it('describes every IdleState with accurate label and tone', () => {
    const nowMs = 1_700_000_000_000
    const nowS = nowMs / 1000

    assert.deepEqual(describeIdleStatus(undefined, nowMs), { label: 'Auto-stop ready', tone: 'muted' })
    assert.deepEqual(describeIdleStatus({ state: 'keep_awake' }, nowMs), { label: 'Keep awake', tone: 'muted' })
    assert.deepEqual(describeIdleStatus({ state: 'disabled' }, nowMs), { label: 'Auto-stop off', tone: 'muted' })

    assert.deepEqual(
      describeIdleStatus({ state: 'active', lastReason: 'network' }, nowMs),
      { label: 'Active · network traffic', tone: 'active' },
    )
    assert.deepEqual(
      describeIdleStatus({ state: 'active', lastReason: 'cpu', cpuPercent: 24 }, nowMs),
      { label: 'Active · CPU 24%', tone: 'active' },
    )
    assert.deepEqual(
      describeIdleStatus({ state: 'active', cpuPercent: 18 }, nowMs),
      { label: 'Active · CPU 18%', tone: 'active' },
    )
    assert.deepEqual(
      describeIdleStatus({ state: 'active' }, nowMs),
      { label: 'Active', tone: 'active' },
    )

    assert.deepEqual(
      describeIdleStatus({ state: 'idle', stopAtS: nowS + 18 * 60 }, nowMs),
      { label: 'Stops in 18m', tone: 'muted' },
    )
    assert.deepEqual(
      describeIdleStatus({ state: 'idle', stopAtS: nowS + 40 }, nowMs),
      { label: 'Stops in <1m', tone: 'muted' },
    )
    assert.deepEqual(
      describeIdleStatus({ state: 'idle', lastReason: 'snooze', stopAtS: nowS + 30 * 60 }, nowMs),
      { label: 'Snoozed · stops in 30m', tone: 'muted' },
    )
    assert.deepEqual(
      describeIdleStatus({ state: 'idle' }, nowMs),
      { label: 'Idle', tone: 'muted' },
    )

    assert.deepEqual(
      describeIdleStatus({ state: 'grace', stopAtS: nowS + 42 }, nowMs),
      { label: 'Stopping in 42s', tone: 'warn' },
    )
    assert.deepEqual(
      describeIdleStatus({ state: 'grace' }, nowMs),
      { label: 'Stopping soon', tone: 'warn' },
    )
  })

  it('formats compact tray badges only for idle, grace, and keep_awake', () => {
    const nowMs = 1_700_000_000_000
    const nowS = nowMs / 1000

    assert.equal(formatTrayIdleBadge(undefined, nowMs), null)
    assert.equal(formatTrayIdleBadge({ state: 'active', lastReason: 'network' }, nowMs), null)
    assert.equal(formatTrayIdleBadge({ state: 'disabled' }, nowMs), null)
    assert.deepEqual(
      formatTrayIdleBadge({ state: 'idle', stopAtS: nowS + 18 * 60 }, nowMs),
      { label: '18m', tone: 'muted' },
    )
    assert.deepEqual(
      formatTrayIdleBadge({ state: 'keep_awake' }, nowMs),
      { label: 'Keep awake', tone: 'muted' },
    )
    assert.deepEqual(
      formatTrayIdleBadge({ state: 'grace', stopAtS: nowS + 42 }, nowMs),
      { label: '42s', tone: 'warn' },
    )
  })

  it('localizes idle labels cleanly without colliding with overview Active in ru/zh/ja', () => {
    const nowMs = 1_700_000_000_000
    const nowS = nowMs / 1000

    setLangForTests('ru', ru)
    assert.equal(describeIdleStatus({ state: 'active' }, nowMs).label, 'Активна')
    assert.equal(describeIdleStatus({ state: 'grace', stopAtS: nowS + 35 }, nowMs).label, 'Остановка через 35с')
    assert.equal(describeIdleStatus({ state: 'idle', stopAtS: nowS + 18 * 60 }, nowMs).label, 'Остановится через 18м')
    assert.equal(describeIdleStatus({ state: 'active', lastReason: 'cpu', cpuPercent: 24 }, nowMs).label, 'Активна · ЦП 24%')

    setLangForTests('zh', zh)
    assert.equal(describeIdleStatus({ state: 'active' }, nowMs).label, '活跃')

    setLangForTests('ja', ja)
    assert.equal(describeIdleStatus({ state: 'active' }, nowMs).label, '稼働中')
  })
})
