/* An idle page costs nothing: once a running profile's page has loaded (its
   projects, its connections), nothing renders again and no timer or frame
   loop runs until the core says something changed. The lists follow the
   core's events, never a timer. */
import { strict as assert } from 'node:assert'
import { after, before, describe, it } from 'node:test'
import { Profiler } from 'react'

import { act, h, renderUi, screen, waitFor } from './render.ts'
import { ProfilePage } from '../src/features/profile/ProfilePage.tsx'

const noop = () => {}
/** Long enough for a timer of a few seconds' period to show up scaled down:
 *  the page's own timers are set in the first second at the latest. */
const IDLE_MS = 600

const live = new Set<number>()
let frames = 0
const real = { setInterval: window.setInterval, clearInterval: window.clearInterval, raf: window.requestAnimationFrame }

before(() => {
  window.setInterval = ((fn: TimerHandler, ms?: number, ...args: unknown[]) => {
    const id = real.setInterval(fn, ms, ...args)
    live.add(id)
    return id
  }) as typeof window.setInterval
  window.clearInterval = ((id?: number) => {
    if (id !== undefined) live.delete(id)
    real.clearInterval(id)
  }) as typeof window.clearInterval
  window.requestAnimationFrame = (cb: FrameRequestCallback) => {
    frames += 1
    return real.raf(cb)
  }
})

after(() => {
  window.setInterval = real.setInterval
  window.clearInterval = real.clearInterval
  window.requestAnimationFrame = real.raf
})

describe('an idle page', () => {
  it('neither renders nor keeps a timer while nothing changes', async () => {
    let commits = 0
    renderUi(h(Profiler, { id: 'page', onRender: () => { commits += 1 } },
      h(ProfilePage, { id: 'client-a', view: 'overview', onView: noop, onOpenFile: noop, onDeleted: noop })))
    // Loaded: the projects and the connection list are there.
    await waitFor(() => assert.ok(screen.getByText('monorepo')), { timeout: 3000 })
    await waitFor(() => assert.equal(screen.queryByLabelText('Loading connections'), null), { timeout: 3000 })
    await act(() => new Promise(resolve => setTimeout(resolve, 200)))
    const settled = { commits, frames }
    await act(() => new Promise(resolve => setTimeout(resolve, IDLE_MS)))
    assert.equal(commits, settled.commits, 'renders while idle')
    assert.equal(frames, settled.frames, 'animation frames while idle')
    assert.equal(live.size, 0, 'intervals left running')
  })
})
