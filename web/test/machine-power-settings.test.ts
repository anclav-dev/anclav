/* Settings → Machines & Power: browser sleep, inactive tab discard, laptop
   battery idle timeout, low-battery local machine stop, and search keywords. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import type { AppSettings } from '../src/shared/api.ts'
import { MachineSettings } from '../src/features/settings/components/MachineSections.tsx'
import { searchSections } from '../src/features/settings/model.ts'

const DEFAULT_IDLE: AppSettings['idle'] = {
  stop: true,
  stopMinutes: 30,
  giveBackMemory: true,
  browserSleep: true,
  browserSleepMinutes: 10,
  tabDiscard: true,
  tabDiscardMinutes: 15,
  batteryShorterIdle: true,
  batteryStopMinutes: 10,
  lowBatteryStopPercent: 0,
}

async function pickOption(selectLabel: string, optionLabel: string): Promise<void> {
  const trigger = screen.getByRole('combobox', { name: selectLabel })
  await act(async () => {
    fireEvent.pointerDown(trigger, { pointerType: 'mouse', button: 0 })
    fireEvent.mouseDown(trigger, { button: 0 })
    fireEvent.click(trigger)
  })
  const option = await screen.findByRole('option', { name: optionLabel })
  await act(async () => {
    fireEvent.pointerDown(option, { pointerType: 'mouse', button: 0 })
    fireEvent.click(option)
  })
}

describe('Settings → Machines & Power controls', () => {
  it('renders browser sleep and tab discard switches with dependent minute selects', async () => {
    const saved: AppSettings[] = []
    renderUi(h(MachineSettings, { value: DEFAULT_IDLE, updates: true, onChange: s => { saved.push(s) } }))

    const browserToggle = screen.getByRole('switch', { name: 'Sleep idle browser' })
    const tabsToggle = screen.getByRole('switch', { name: 'Unload inactive tabs' })
    assert.equal(browserToggle.getAttribute('aria-checked'), 'true')
    assert.equal(tabsToggle.getAttribute('aria-checked'), 'true')
    assert.ok(screen.getByText('Sleep browser after'))
    assert.ok(screen.getByText('Unload tabs after'))

    await pickOption('Sleep browser after', '30 minutes')
    await waitFor(() => assert.equal(saved.at(-1)?.idle.browserSleepMinutes, 30), { timeout: 3000 })

    await pickOption('Unload tabs after', '60 minutes')
    await waitFor(() => assert.equal(saved.at(-1)?.idle.tabDiscardMinutes, 60), { timeout: 3000 })

    await userClick(browserToggle)
    await waitFor(() => assert.equal(saved.at(-1)?.idle.browserSleep, false), { timeout: 3000 })
    assert.equal(screen.queryByText('Sleep browser after'), null)

    await userClick(tabsToggle)
    await waitFor(() => assert.equal(saved.at(-1)?.idle.tabDiscard, false), { timeout: 3000 })
    assert.equal(screen.queryByText('Unload tabs after'), null)
  })

  it('renders the Power section with battery timeout toggle and low-battery threshold select', async () => {
    const saved: AppSettings[] = []
    renderUi(h(MachineSettings, { value: DEFAULT_IDLE, updates: true, onChange: s => { saved.push(s) } }))

    assert.ok(screen.getByText('Power'))
    assert.ok(screen.getByText(/remote servers are never affected/))
    const batteryToggle = screen.getByRole('switch', { name: 'Shorter idle timeout on battery' })
    assert.equal(batteryToggle.getAttribute('aria-checked'), 'true')
    assert.ok(screen.getByText('Stop on battery after'))

    await pickOption('Stop on battery after', '15 minutes')
    await waitFor(() => assert.equal(saved.at(-1)?.idle.batteryStopMinutes, 15), { timeout: 3000 })

    await userClick(batteryToggle)
    await waitFor(() => assert.equal(saved.at(-1)?.idle.batteryShorterIdle, false), { timeout: 3000 })
    assert.equal(screen.queryByText('Stop on battery after'), null)

    await pickOption('Stop local machines on low battery', 'Below 20%')
    await waitFor(() => assert.equal(saved.at(-1)?.idle.lowBatteryStopPercent, 20), { timeout: 3000 })
  })

  it('disables shorter battery timeout and hides Stop on battery after when Stop unused machines is off', async () => {
    const saved: AppSettings[] = []
    renderUi(h(MachineSettings, { value: DEFAULT_IDLE, updates: true, onChange: s => { saved.push(s) } }))

    const stopToggle = screen.getByRole('switch', { name: 'Stop unused machines' })
    const batteryToggle = screen.getByRole('switch', { name: 'Shorter idle timeout on battery' })
    assert.equal(batteryToggle.getAttribute('aria-disabled'), null)
    assert.ok(screen.getByText('Stop on battery after'))

    await userClick(stopToggle)
    await waitFor(() => assert.equal(saved.at(-1)?.idle.stop, false), { timeout: 3000 })
    assert.equal(batteryToggle.getAttribute('aria-disabled'), 'true')
    assert.equal(screen.queryByText('Stop on battery after'), null)
    assert.ok(screen.getByText(/Turn on Stop unused machines above/))
  })

  it('indexes browser sleep, tabs discard, battery, and power under Settings → Machines search', () => {
    for (const query of ['browser', 'sleep', 'tabs', 'discard', 'battery', 'power']) {
      const ids = searchSections(query).map(item => item.id)
      assert.ok(ids.includes('machines'), `expected "${query}" to match Settings → Machines`)
    }
  })
})
