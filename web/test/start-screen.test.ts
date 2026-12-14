/* The start screen: the wordmark with one line — what the app does, or why it
   could not start with «Retry»; and it waits a moment before it shows. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen } from './render.ts'
import { StartScreen } from '../src/app/StartScreen.tsx'
import { msUntilStartScreen } from '../src/app/start-screen-delay.ts'

describe('the start screen', () => {
  it('says what the app is doing', () => {
    renderUi(h(StartScreen, { status: 'Loading profiles…' }))
    assert.equal(screen.getByRole('status').textContent, 'Loading profiles…')
    assert.equal(screen.queryByRole('button', { name: 'Retry' }), null)
  })

  it('says why it could not start and tries again', async () => {
    let tries = 0
    renderUi(h(StartScreen, { failure: 'The core did not answer.', onRetry: () => { tries += 1 } }))
    assert.equal(screen.getByRole('status').textContent, 'The core did not answer.')
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Retry' })) })
    assert.equal(tries, 1)
  })

  it('never waits past 150 ms from the window opening', () => {
    const wait = msUntilStartScreen()
    assert.ok(wait >= 0 && wait <= 150)
  })
})
