/* Profile 3 collapsible resource cards (CPU / RAM / Disk) + auto-action
   reasons & persistent dismissible auto-stop notices (DECISIONS.md L88–L91). */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import { ControlHubStatusGrid } from '../src/features/profile/ControlHubStatusGrid.tsx'
import { eventTone, eventWords } from '../src/features/profile/event-words.ts'
import { ProfileHeader } from '../src/features/profile/ProfileHeader.tsx'
import { MachineRow } from '../src/features/profiles/OverviewMachineRow.tsx'
import { api, type ProfileDetail } from '../src/shared/api.ts'
import { FAST_EVERY_MS, usageEvery } from '../src/shared/lib/use-usage.ts'
import { setLangForTests } from '../src/shared/i18n/index.ts'
import { ru } from '../src/shared/i18n/ru.ts'
import { autoStopNoticeText, stateHint, stateWord } from '../src/shared/profile-words.ts'
import {
  clearStopNoticesForActive, dismissStopNotice, isStopNoticeDismissed, resetStopNoticesForTests,
} from '../src/shared/stop-notice-store.ts'
import { readStored, removeStored, STORAGE_KEYS } from '../src/shared/storage.ts'

const savedUsage = api.usage
const savedUsageHistory = api.usageHistory
const savedDiskUse = api.diskUse

afterEach(() => {
  api.usage = savedUsage
  api.usageHistory = savedUsageHistory
  api.diskUse = savedDiskUse
  removeStored(STORAGE_KEYS.profileMetricsCollapsed)
  removeStored(STORAGE_KEYS.dismissedStopNotices)
  resetStopNoticesForTests()
  setLangForTests('en')
})

function sampleProfile(over: Partial<ProfileDetail> = {}): ProfileDetail {
  return {
    id: 'p-track1',
    name: 'Track 1',
    state: 'stopped',
    exit: 'none',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    projects: 0,
    browserCap: 'notInstalled',
    location: 'local',
    runtimeMode: 'micro_vm',
    encrypted: false,
    components: [],
    device: {
      hostname: 'vm-t1', user: 'dev', cpu: 'neoverse-n1', timezone: 'UTC', locale: 'en_US.UTF-8',
      mac: '52:54:00:00:00:01', machineId: 'a'.repeat(32), diskSerial: 'b'.repeat(20),
    },
    resources: { cores: 4, memoryMib: 4096, diskMib: 64 * 1024 },
    exitView: { kind: 'none', hasPassword: false },
    exitPin: { mode: 'off' },
    sshAlias: 'anclav-p-track1',
    sshConfigEnabled: false,
    hostBuildEnabled: false,
    hostBuildMode: 'off',
    stale: false,
    exitChanged: false,
    outdated: false,
    privacy: { presets: [], blocked: [] },
    sizes: {
      maxCores: 10, minMemoryMib: 512, maxMemoryMib: 16384, comfortableMemoryMib: 12288,
      minDiskMib: 8192, comfortableDiskMib: 100 * 1024, maxDiskMib: 512 * 1024,
    },
    ...over,
  }
}

describe('Profile 3 collapsible resource cards (CPU / RAM / Disk)', () => {
  it('persists collapsed state, shows inline summary when collapsed, and handles Direct VPS', async () => {
    api.diskUse = async () => 3_200_000_000
    const profile = sampleProfile({ state: 'stopped', stopReason: 'idle', stoppedIdle: true })
    const view = renderUi(h(ControlHubStatusGrid, { profile, running: false }))

    await waitFor(() => assert.ok(screen.getByText('3.2 GB')))
    assert.ok(screen.getByText('of 4 GB'))
    assert.ok(screen.getByText('of 64 GB'))
    assert.ok(view.container.querySelector('[data-slot="proportion-bar"]'))

    const toggle = view.container.querySelector('[data-metrics-toggle]') as HTMLButtonElement
    assert.equal(toggle.getAttribute('aria-expanded'), 'true')
    await userClick(toggle)
    assert.equal(toggle.getAttribute('aria-expanded'), 'false')
    assert.equal(readStored(STORAGE_KEYS.profileMetricsCollapsed), '1')
    assert.equal(view.container.querySelector('[data-slot="stat-strip"]'), null)
    assert.ok(view.container.querySelector('[data-metrics-summary]')?.textContent?.includes('3.2 GB'))
    view.unmount()

    // Remount remembers collapsed state.
    const remount = renderUi(h(ControlHubStatusGrid, { profile, running: false }))
    assert.equal(remount.container.querySelector('[data-slot="stat-strip"]'), null)
    await userClick(remount.container.querySelector('[data-metrics-toggle]') as HTMLElement)
    assert.equal(readStored(STORAGE_KEYS.profileMetricsCollapsed), '0')
    assert.ok(remount.container.querySelector('[data-slot="stat-strip"]'))
    remount.unmount()

    // Direct VPS shows real server disk usage (never IP or serverName as Disk value) without local disk polling.
    let diskCalls = 0
    api.diskUse = async () => { diskCalls += 1; return 1 }
    const direct = sampleProfile({
      id: 'vps-1', location: 'server', runtimeMode: 'direct_host', serverName: '203.0.113.7', state: 'running',
      serverDiskUsedBytes: 26_400_000_000, serverDiskTotalBytes: 80_000_000_000, serverDiskFreeBytes: 53_600_000_000,
    })
    const directView = renderUi(h(ControlHubStatusGrid, { profile: direct, running: true }))
    assert.equal(diskCalls, 0)
    assert.ok(directView.container.textContent?.includes('26.4 GB'))
    assert.ok(directView.container.textContent?.includes('of 80 GB'))
    assert.equal(directView.container.textContent?.includes('203.0.113.7'), false, 'never show raw IP in Disk or CPU cards')
    directView.unmount()

    // Unchecked Direct VPS shows honest placeholder instead of IP/serverName.
    const uncheckedDirect = sampleProfile({
      id: 'vps-2', location: 'server', runtimeMode: 'direct_host', serverName: '203.0.113.9', state: 'stopped',
    })
    const uncheckedView = renderUi(h(ControlHubStatusGrid, { profile: uncheckedDirect, running: false }))
    assert.ok(uncheckedView.container.textContent?.includes('Direct VPS · check server to read disk'))
    assert.equal(uncheckedView.container.textContent?.includes('203.0.113.9'), false)
    uncheckedView.unmount()
  })

  it('gates 1/sec fast usage polling on actual hub visibility', async () => {
    let usageCalls = 0
    api.usage = async () => {
      usageCalls += 1
      return {
        app: { memory: 1 },
        total: { memory: 1 },
        cores: 8,
        machines: { 'p-vis': { memory: 512_000_000, cpu: 12, up: 300 } },
      }
    }
    api.usageHistory = async () => []
    api.diskUse = async () => 1_000_000_000
    const profile = sampleProfile({ id: 'p-vis', state: 'running' })

    const hidden = renderUi(h(ControlHubStatusGrid, { profile, running: true, visible: false }))
    assert.equal(usageCalls, 0, 'hidden hub never polls api.usage()')
    assert.notEqual(usageEvery(), FAST_EVERY_MS, 'hidden hub never activates 1/sec fast usage')

    hidden.rerender(h(ControlHubStatusGrid, { profile, running: true, visible: true }))
    await waitFor(() => assert.equal(usageEvery(), FAST_EVERY_MS))
    assert.ok(usageCalls >= 1, 'visible running hub reads live usage')

    hidden.rerender(h(ControlHubStatusGrid, { profile, running: true, visible: false }))
    await waitFor(() => assert.notEqual(usageEvery(), FAST_EVERY_MS))
    hidden.unmount()
  })
})

describe('Auto-action reasons & persistent dismissible stop notices', () => {
  it('words idle, low-battery, and error stop states in EN and RU, and formats low_battery events', () => {
    assert.equal(stateWord('stopped', { stopReason: 'idle', stoppedIdle: true }), 'Stopped due to inactivity')
    assert.equal(stateWord('stopped', { stopReason: 'lowBattery', stopBatteryPercent: 15 }), 'Stopped due to low battery')
    assert.equal(stateWord('failed'), 'Stopped with an error')
    assert.equal(autoStopNoticeText('lowBattery', 15), 'Stopped due to low battery (15%)')
    assert.match(stateHint('stopped', undefined, false, { stopReason: 'lowBattery', stopBatteryPercent: 12 }), /12%/)
    assert.equal(
      eventWords({ at: 0, kind: 'stopped', facts: { by: 'low_battery', percent: '14' } }),
      'Machine stopped due to low battery (14%)',
    )
    assert.equal(eventTone({ at: 0, kind: 'stopped', facts: { by: 'low_battery', percent: '14' } }), 'warning')

    setLangForTests('ru', ru)
    assert.equal(stateWord('stopped', { stopReason: 'idle' }), 'Остановлена из-за бездействия')
    assert.equal(stateWord('stopped', { stopReason: 'lowBattery' }), 'Остановлена из-за низкого заряда батареи')
    assert.equal(stateWord('failed'), 'Остановлена с ошибкой')
  })

  it('shows persistent auto-stop notice in ProfileHeader and OverviewMachineRow until dismissed, and clears dismissal on active', async () => {
    const profile = sampleProfile({ id: 'auto-1', state: 'stopped', stopReason: 'lowBattery', stopBatteryPercent: 15 })
    const header = renderUi(h(ProfileHeader, { profile, alertsOnly: true }))
    const notice = header.container.querySelector('[data-auto-stop-notice]')
    assert.ok(notice, 'persistent notice shown for auto-stopped profile')
    assert.ok(notice.textContent?.includes('Stopped due to low battery (15%)'))

    // Dismiss persists across remounts and hides Overview row notice too.
    await userClick(screen.getByRole('button', { name: 'Dismiss notice' }))
    assert.equal(isStopNoticeDismissed('auto-1'), true)
    assert.equal(header.container.querySelector('[data-auto-stop-notice]'), null)
    header.unmount()

    const rowView = renderUi(h(MachineRow, {
      profile, folder: undefined, folders: [], glance: undefined, loaded: true, address: undefined, now: 1_765_000_000,
      onOpen: () => {}, onCreateFolder: () => {}, onEditAppearance: () => {},
    }))
    assert.equal(rowView.container.querySelector('[data-auto-stop-notice]'), null, 'Overview shares dismissal')
    assert.ok(rowView.container.textContent?.includes('Stopped due to low battery'), 'state column still explains why')
    rowView.unmount()

    // Starting / running clears dismissal so a future auto-stop shows a fresh notice.
    dismissStopNotice('auto-1')
    clearStopNoticesForActive([{ id: 'auto-1', state: 'running' }])
    assert.equal(isStopNoticeDismissed('auto-1'), false)
    const fresh = renderUi(h(ProfileHeader, { profile, alertsOnly: true }))
    assert.ok(fresh.container.querySelector('[data-auto-stop-notice]'))
    fresh.unmount()
  })
})
