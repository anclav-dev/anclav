/* Settings → Guest image → Updates, over the sample core (`api-preview-image`,
   whose download runs through its steps in a few seconds): an installed image
   is told once (the toast and `onInstalled`), however often the page renders
   again with a new callback after it. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'
import { useState } from 'react'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import { ImageUpdateRow } from '../src/features/image/ImageUpdateRow.tsx'

const SETTLE = { timeout: 8000 }

describe('guest image update row', () => {
  it('tells an installed image once, however often the page renders after it', async () => {
    const installed: number[] = []
    const Page = () => {
      const [renders, setRenders] = useState(0)
      // A new function on each render, as a caller's callback may be.
      return h('div', null,
        h('button', { onClick: () => setRenders(renders + 1) }, `Render ${renders}`),
        h(ImageUpdateRow, { onInstalled: () => { installed.push(installed.length + 1) } }))
    }
    renderUi(h(Page))
    await userClick(screen.getByRole('button', { name: 'Check for updates' }))
    await userClick(await screen.findByRole('button', { name: /^Download/ }))
    await waitFor(() => assert.equal(installed.length, 1), SETTLE)
    await userClick(screen.getByRole('button', { name: /^Render/ }))
    await userClick(screen.getByRole('button', { name: /^Render/ }))
    assert.equal(installed.length, 1)
    assert.equal(screen.getAllByText('VM runtime installed').length, 1, 'one toast')
  })
})
