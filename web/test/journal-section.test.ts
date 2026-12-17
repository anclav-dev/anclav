/* JournalSection UX safety: confirmation dialog before enabling local CA
   inspection, normalizing `keep: false` when turning off, and clear
   "Reading starts when the machine starts again" notice. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import { JournalSection } from '../src/features/profile/JournalSection.tsx'
import { api, type JournalSettings, type JournalView } from '../src/shared/api.ts'

describe('JournalSection confirmation, normalization, and restart notice', () => {
  it('requires confirmation to enable, normalizes keep on disable, and shows restart notice', async () => {
    const origRows = api.journalRows
    const origSet = api.setJournal
    const saved: JournalSettings[] = []
    let currentView: JournalView = {
      settings: { on: false, keep: false },
      tunnel: false,
      running: true,
      reading: false,
      rows: [],
    }
    api.journalRows = () => Promise.resolve(currentView)
    api.setJournal = (_id, next) => {
      saved.push(next)
      currentView = { ...currentView, settings: next }
      return Promise.resolve()
    }

    try {
      const ui = renderUi(h(JournalSection, { profileId: 'personal', running: true }))
      const readSwitch = await screen.findByRole('switch', { name: 'Read the agents’ requests' })
      await waitFor(() => assert.equal(readSwitch.hasAttribute('disabled'), false))

      // Turning on opens ConfirmDialog without calling api.setJournal yet.
      await userClick(readSwitch)
      assert.ok(await screen.findByText('Turn on the request journal?'))
      assert.equal(saved.length, 0)

      // Confirming enables the journal and surfaces "Reading starts when the machine starts again".
      await userClick(screen.getByRole('button', { name: 'Turn on' }))
      await waitFor(() => assert.deepEqual(saved, [{ on: true, keep: false }]))
      assert.ok(await screen.findByText('Reading starts when the machine starts again'))

      // Turning off while keep is true normalizes keep to false.
      currentView = { ...currentView, settings: { on: true, keep: true } }
      ui.unmount()

      const ui2 = renderUi(h(JournalSection, { profileId: 'personal', running: true }))
      const readSwitch2 = await screen.findByRole('switch', { name: 'Read the agents’ requests' })
      await waitFor(() => assert.equal(readSwitch2.getAttribute('aria-checked'), 'true'))
      await userClick(readSwitch2)
      await waitFor(() => assert.deepEqual(saved.at(-1), { on: false, keep: false }))
      ui2.unmount()
    } finally {
      api.journalRows = origRows
      api.setJournal = origSet
    }
  })
})
