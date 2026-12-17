/* Hover hints stay whole inside the window (docs/DESIGN.md §15): every hint's
   positioner flips its side when there is no room and slides along its
   control near an edge (never flips its alignment off-screen), and the hint
   is never wider than the room there is. The test DOM has no layout, so the
   placement rules are checked as the shared component passes them, and the
   width cap on the hint the person sees. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, waitFor } from './render.ts'
import { IconButton } from '../src/shared/ui/button.tsx'
import { HINT_COLLISION_AVOIDANCE } from '../src/shared/ui/hint-placement.ts'

describe('hint placement', () => {
  it('flips to the free side and slides in from the window\'s edge', () => {
    assert.equal(HINT_COLLISION_AVOIDANCE.side, 'flip')
    assert.equal(HINT_COLLISION_AVOIDANCE.align, 'shift', 'a hint at the edge moves in rather than being cut')
  })

  it('never makes a hint wider than the room left in the window', async () => {
    renderUi(h('div', { style: { display: 'flex', justifyContent: 'flex-end' } },
      h(IconButton, { label: 'Profile settings', hint: 'Network, apps, hardware and other settings of this profile', hintSide: 'bottom' }, 'x')))
    const button = screen.getByRole('button', { name: 'Profile settings' })
    await act(async () => {
      fireEvent.pointerEnter(button, { pointerType: 'mouse' })
      fireEvent.mouseEnter(button)
      fireEvent.mouseMove(button)
    })
    const popup = await waitFor(() => {
      const el = document.querySelector('[data-slot="tooltip-popup"][data-open]')
      assert.ok(el)
      return el as HTMLElement
    }, { timeout: 2000 })
    assert.ok(popup.className.includes('max-w-[min(25rem,var(--available-width))]'))
    assert.equal(popup.getAttribute('data-side'), 'bottom')
    assert.equal(popup.getAttribute('data-align'), 'end', 'under a top bar control it lines up with the control\'s end')
  })
})
