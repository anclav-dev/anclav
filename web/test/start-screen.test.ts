/* The start screen: the wordmark with an indeterminate progress bar and one
   stable line — what the app does, or why it could not start with «Retry»;
   rapid status hops are smoothed so the footer never strobes on fast starts. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, waitFor } from './render.ts'
import { StartGate } from '../src/app/StartGate.tsx'
import { StartScreen } from '../src/app/StartScreen.tsx'
import { msUntilStartScreen, resetStartScreenClockForTest } from '../src/app/start-screen-delay.ts'
import { api } from '../src/shared/api.ts'
import { refreshProfiles } from '../src/shared/profiles-store.ts'

describe('the start screen', () => {
  it('says what the app is doing and shows the smooth progress bar', () => {
    resetStartScreenClockForTest()
    const view = renderUi(h(StartScreen, { status: 'Loading profiles…' }))
    assert.equal(screen.getByRole('status').textContent, 'Loading profiles…')
    assert.ok(Boolean(view.container.querySelector('.start-progress-bar')))
    assert.equal(screen.queryByRole('button', { name: 'Retry' }), null)
  })

  it('says why it could not start, hides the progress bar, and tries again', async () => {
    resetStartScreenClockForTest()
    let tries = 0
    const view = renderUi(h(StartScreen, { failure: 'The core did not answer.', onRetry: () => { tries += 1 } }))
    assert.equal(screen.getByRole('status').textContent, 'The core did not answer.')
    assert.equal(Boolean(view.container.querySelector('.start-progress-bar')), false)
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Retry' })) })
    assert.equal(tries, 1)
  })

  it('never waits past 150 ms from the window opening', () => {
    const wait = msUntilStartScreen()
    assert.ok(wait >= 0 && wait <= 150)
  })

  it('holds the active status line during rapid stage changes and exit instead of strobing or blanking', async () => {
    resetStartScreenClockForTest()
    const view = renderUi(h(StartScreen, { status: 'Starting…', statusHoldMs: 120 }))
    assert.equal(screen.getByRole('status').textContent, 'Starting…')
    view.rerender(h(StartScreen, { status: 'Loading profiles…', statusHoldMs: 120 }))
    // Immediate rapid hop is absorbed while within statusHoldMs.
    assert.equal(screen.getByRole('status').textContent, 'Starting…')
    await waitFor(() => assert.equal(screen.getByRole('status').textContent, 'Loading profiles…'))
    // Clearing status on exit preserves the last shown line instead of blanking it.
    view.rerender(h(StartScreen, { status: undefined, exiting: true, statusHoldMs: 120 }))
    assert.equal(view.container.querySelector('p')?.textContent, 'Loading profiles…')
    view.unmount()
  })

  it('holds briefly on fast startup, fades out with pointer-events-none, then unmounts cleanly', async () => {
    const origList = api.listProfiles
    resetStartScreenClockForTest()
    api.listProfiles = async () => []
    try {
      refreshProfiles()
      const view = renderUi(h(StartGate, { windowsDesktop: false, minShowMs: 30, exitMs: 180 }))
      await waitFor(() => assert.ok(Boolean(view.container.querySelector('[data-start-exiting]'))))
      const overlay = view.container.querySelector('[data-start-exiting]') as HTMLElement
      assert.ok(overlay.className.includes('pointer-events-none'))
      assert.ok(overlay.className.includes('opacity-0'))
      assert.ok(overlay.className.includes('transition-[opacity,scale]'))
      assert.equal(overlay.hasAttribute('data-start-screen'), false)
      await waitFor(() => assert.equal(Boolean(view.container.querySelector('[data-start-exiting]')), false))
      view.unmount()
    } finally {
      api.listProfiles = origList
    }
  })
})
