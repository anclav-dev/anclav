/* The app's meter is read each second only while a live chart of each second
   is shown (the top bar's memory popover), and back to every two seconds the
   moment it closes or unmounts (lightness: nothing faster than needed). */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { MemoryFact } from '../src/app/TopBarMemoryFact.tsx'
import { api } from '../src/shared/api.ts'
import { FAST_EVERY_MS, requestFastUsage, usageEvery, useFastUsage } from '../src/shared/lib/use-usage.ts'

const savedUsage = api.usage
afterEach(() => { api.usage = savedUsage })

describe('usage pace', () => {
  it('reads each second while asked, and slows down after the last release', () => {
    assert.equal(usageEvery(), 2000)
    const a = requestFastUsage()
    const b = requestFastUsage()
    assert.equal(usageEvery(), FAST_EVERY_MS)
    a()
    a()
    assert.equal(usageEvery(), FAST_EVERY_MS, 'a second release of the same request changes nothing')
    b()
    assert.equal(usageEvery(), 2000)
  })

  it('stops the fast pace when the component that asked unmounts', () => {
    function Chart() {
      useFastUsage()
      return h('span', null, 'chart')
    }
    const view = renderUi(h(Chart))
    assert.equal(usageEvery(), FAST_EVERY_MS)
    view.unmount()
    assert.equal(usageEvery(), 2000)
  })

  it('goes fast while the memory popover is open and back the moment it closes', async () => {
    api.usage = async () => ({ app: { memory: 1 }, total: { memory: 1 }, machines: {} })
    renderUi(h(MemoryFact, { profileId: 'p-pace',
      use: { memory: Math.round(2.8 * 1024 ** 3), cpu: 5, up: 600 },
      hardware: { cpu: 'Neoverse-N1', cores: 2, memoryMib: 4096 },
      hostCores: 8,
    }))
    assert.equal(usageEvery(), 2000, 'closed: the usual pace')
    await userClick(screen.getByRole('button', { name: /2\.8 GB/ }))
    await waitFor(() => assert.ok(document.querySelector('[data-topbar-popover="ram"]')))
    assert.equal(usageEvery(), FAST_EVERY_MS, 'open: each second')
    await act(async () => { document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })) })
    await waitFor(() => assert.ok(!document.querySelector('[data-topbar-popover="ram"]')))
    await waitFor(() => assert.equal(usageEvery(), 2000, 'closed again: the fast reading stopped'))
  })
})
