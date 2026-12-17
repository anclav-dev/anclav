/* A profile's browser window never loads forever: a screen that does not come
   within its deadline, or a start the machine says failed, shows why, with
   «Retry» and the machine's words to copy. */
import { strict as assert } from 'node:assert'
import { afterEach, beforeEach, describe, it } from 'node:test'

import { act, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { api, type BrowserWindowState, type CoreApi } from '../src/shared/api.ts'
import { BrowserWindow } from '../src/features/browser/BrowserWindow.tsx'

type Stubbed = Pick<CoreApi, 'browserOpen' | 'browserState' | 'onBrowserState' | 'onBrowserPage'>

describe('the browser window', () => {
  let was: Stubbed
  let opens = 0
  let tell: (s: BrowserWindowState) => void = () => {}

  beforeEach(() => {
    was = { browserOpen: api.browserOpen, browserState: api.browserState, onBrowserState: api.onBrowserState, onBrowserPage: api.onBrowserPage }
    opens = 0
    // The machine takes the request and then says nothing more.
    api.browserOpen = async () => {
      opens += 1
      return { screen: [1920, 1080], avail: [1920, 1080], window: [0, 0, 1280, 800] }
    }
    api.browserState = async () => ({ name: 'Work', run: null, failed: null })
    api.onBrowserState = listener => { tell = listener; return () => {} }
    api.onBrowserPage = () => () => {}
  })
  afterEach(() => { Object.assign(api, was) })

  it('shows an error once no screen came within its deadline, and asks again on «Retry»', async () => {
    renderUi(h(BrowserWindow, { screenWithin: 50 }))
    assert.ok(screen.getByLabelText('Starting the browser'))
    await waitFor(() => assert.equal(opens, 1))
    // The deadline is armed by an effect once the machine took the request.
    // React runs effects of a render made during an `act` scope only as the
    // scope ends, so a fixed sleep inside one `act` may end before the clock
    // even started: look for the error until it shows instead.
    const alert = await screen.findByRole('alert', {}, { timeout: 2000 })
    assert.match(alert.textContent ?? '', /The browser showed no screen in time\./)
    assert.ok(screen.getByRole('button', { name: 'Copy details' }))
    assert.equal(opens, 1)
    await userClick(screen.getByRole('button', { name: 'Retry' }))
    assert.equal(opens, 2)
    assert.ok(screen.getByLabelText('Starting the browser'))
  })

  it('says at once that the machine could not start the browser', async () => {
    renderUi(h(BrowserWindow, { screenWithin: 60_000 }))
    await waitFor(() => assert.equal(opens, 1))
    await act(async () => tell({
      name: 'Work',
      run: null,
      failed: { kind: 'failed', code: 'browserFailed', params: { detail: 'Xvnc: no display' } },
    }))
    const alert = await waitFor(() => screen.getByRole('alert'))
    assert.match(alert.textContent ?? '', /The browser stopped as it started\./)
    assert.ok(screen.getByRole('button', { name: 'Copy details' }))
  })
})
