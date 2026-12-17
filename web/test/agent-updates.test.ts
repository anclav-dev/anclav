/* Settings → Machines: «Update agents automatically», on unless turned off,
   saved at once with what the core answers. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import type { AppSettings } from '../src/shared/api.ts'
import { MachineSettings } from '../src/features/settings/components/MachineSections.tsx'

const idle = { stop: true, stopMinutes: 30, giveBackMemory: true, browserSleep: true, browserSleepMinutes: 10, tabDiscard: true, tabDiscardMinutes: 15, batteryShorterIdle: true, batteryStopMinutes: 10, lowBatteryStopPercent: 0 }

describe('agent updates', () => {
  it('shows the setting with its hint and saves a change at once', async () => {
    const saved: AppSettings[] = []
    renderUi(h(MachineSettings, { value: idle, updates: true, onChange: s => { saved.push(s) } }))
    const toggle = screen.getByRole('switch', { name: 'Update AI agents automatically' })
    assert.equal(toggle.getAttribute('aria-checked'), 'true')
    assert.ok(screen.getByText(/install through the machine's network when it starts and while it runs, never while a session uses them/))
    await userClick(toggle)
    await waitFor(() => assert.equal(saved.at(-1)?.updateHarnesses, false), { timeout: 3000 })
    assert.equal(toggle.getAttribute('aria-checked'), 'false')
  })
})
