/* Country flags are drawn, never emoji: the bundled flat SVG of the code
   (`country-flag-icons`, one lazy chunk per country), 21 × 14 with 2 px
   corners and a hairline; a code with no flag draws nothing; the top bar's
   exit shows «[flag] US». */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { h, renderUi, waitFor } from './render.ts'
import { FLAG_SVGS, hasFlag } from '../src/shared/flag-svgs.ts'
import { Flag } from '../src/shared/ui/flag.tsx'
import { ExitFact } from '../src/app/TopBarExitFact.tsx'
import type { ProfileSummary } from '../src/shared/api.ts'


describe('Flag', () => {
  it('draws the country\'s SVG at the size of the icons beside it', async () => {
    const { container } = renderUi(h(Flag, { code: 'us' }))
    const box = container.querySelector('[data-flag="US"]') as HTMLElement
    assert.ok(box, 'a box of its size shows at once, while the flag loads')
    for (const cls of ['h-3.5', 'w-[21px]', 'rounded-xs', 'outline-1']) assert.ok(box.classList.contains(cls), cls)
    const img = await waitFor(() => {
      const el = box.querySelector('img')
      assert.ok(el)
      return el
    })
    assert.ok(img.getAttribute('src')?.startsWith('data:image/svg+xml,'), 'bundled, no network')
    assert.equal(img.getAttribute('alt'), '')
  })

  it('draws nothing for a code it has no flag for', () => {
    assert.equal(hasFlag('ZZ'), false)
    assert.equal(hasFlag(undefined), false)
    assert.ok(Object.keys(FLAG_SVGS).length > 240, 'every country of the set')
    const { container } = renderUi(h(Flag, { code: 'ZZ' }))
    assert.equal(container.innerHTML, '')
  })

  it('shows «[flag] US» for the top bar\'s exit', async () => {
    const profile = { id: 'f', name: 'F', state: 'running', exit: 'socks5', hardware: { cpu: 'x', cores: 2, memoryMib: 2048 }, projects: 0, browserCap: 'ready' } as unknown as ProfileSummary
    const { container } = renderUi(h(ExitFact, { profile, addr: { ip: '203.0.113.7', country: 'US' }, running: true, label: 'US' }))
    const exit = container.querySelector('[data-profile-exit]') as HTMLElement
    assert.ok(exit.querySelector('[data-flag="US"]'))
    assert.equal(exit.textContent, 'US')
  })
})
