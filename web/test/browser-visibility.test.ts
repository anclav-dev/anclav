/* The browser's screen is connected only while its page is on screen: the
   connection holds the machine's viewer lease, and a minimized, hidden or
   covered window must not keep the machine and its browser awake. */
import { strict as assert } from 'node:assert'
import { afterEach, beforeEach, describe, it } from 'node:test'

import { act, h, renderUi, screen, waitFor } from './render.ts'
import { api, CoreError, type BrowserWindowState, type CoreApi } from '../src/shared/api.ts'
import { BrowserSurface } from '../src/features/browser/BrowserSurface.tsx'

type Stubbed = Pick<CoreApi, 'browserOpen' | 'browserState' | 'onBrowserState' | 'onBrowserPage' | 'openView' | 'openViewWs'>

let hidden = false

/** The server's side of an RFB handshake with no security, up to `ServerInit`:
 *  enough for noVNC to say it is connected. */
const HANDSHAKE = [
  'RFB 003.008\n',
  '\x01\x01',
  '\x00\x00\x00\x00',
  // 1280x800, 32 bpp, depth 24, little-endian true colour (8 bits a channel), named «Work».
  '\x05\x00\x03\x20' + '\x20\x18\x00\x01\x00\xff\x00\xff\x00\xff\x10\x08\x00\x00\x00\x00' + '\x00\x00\x00\x04Work',
]

/** happy-dom draws nothing: a 2D context that takes every call, enough for
 *  noVNC to size its screen. */
function quietContext(): unknown {
  const image = (w: number, h: number) => ({ width: w, height: h, data: new Uint8ClampedArray(Math.max(1, w * h * 4)) })
  return new Proxy({}, {
    get: (_, name) => name === 'getImageData' || name === 'createImageData'
      ? (...a: number[]) => image(a[2] ?? a[0] ?? 1, a[3] ?? a[1] ?? 1)
      : () => {},
    set: () => true,
  })
}

async function setHidden(next: boolean) {
  hidden = next
  await act(async () => { document.dispatchEvent(new Event('visibilitychange')) })
}

describe('the browser screen follows the page being on screen', () => {
  let was: Stubbed
  const getContext = HTMLCanvasElement.prototype.getContext
  let opens = 0
  let closes = 0
  let tell: (s: BrowserWindowState) => void = () => {}
  let serve: (bytes: string) => void = () => {}

  async function connect() {
    for (const bytes of HANDSHAKE) await act(async () => { serve(bytes); await new Promise(done => setTimeout(done, 5)) })
  }

  beforeEach(() => {
    was = {
      browserOpen: api.browserOpen,
      browserState: api.browserState,
      onBrowserState: api.onBrowserState,
      onBrowserPage: api.onBrowserPage,
      openView: api.openView,
      openViewWs: api.openViewWs,
    }
    opens = 0
    closes = 0
    hidden = false
    Object.defineProperty(document, 'hidden', { configurable: true, get: () => hidden })
    HTMLCanvasElement.prototype.getContext = (() => quietContext()) as never
    api.browserOpen = async () => ({ screen: [1280, 800], avail: [1280, 800], window: [0, 0, 1280, 800] })
    api.browserState = async () => ({ name: 'Work', run: 1, failed: null })
    api.onBrowserState = listener => { tell = listener; return () => {} }
    api.onBrowserPage = () => () => {}
    api.openViewWs = () => Promise.reject(new CoreError({ kind: 'notRunning', code: 'notRunning' }))
    api.openView = async onEvent => {
      opens += 1
      serve = bytes => onEvent({ kind: 'data', data: Uint8Array.from(bytes, c => c.charCodeAt(0)).buffer })
      return { write: async () => {}, close: async () => { closes += 1 } }
    }
  })
  afterEach(() => {
    Object.assign(api, was)
    Reflect.deleteProperty(document, 'hidden')
    HTMLCanvasElement.prototype.getContext = getContext
  })

  it('lets the screen go while hidden and connects again, loading visibly, once shown', async () => {
    renderUi(h(BrowserSurface, { screenWithin: 50 }))
    await waitFor(() => assert.equal(opens, 1))
    await connect()
    assert.equal(screen.queryByLabelText('Starting the browser'), null, 'the screen is live')
    await setHidden(true)
    assert.equal(closes, 1, 'a hidden page holds no screen connection')
    // Hidden longer than the screen's deadline: nothing is late while no one looks.
    await act(() => new Promise(done => setTimeout(done, 120)))
    assert.equal(screen.queryByRole('alert'), null)
    assert.equal(opens, 1)
    await setHidden(false)
    await waitFor(() => assert.equal(opens, 2))
    assert.ok(screen.getByLabelText('Starting the browser'))
  })

  it('says the browser was closed when its run ended while the page was hidden', async () => {
    renderUi(h(BrowserSurface, { screenWithin: 60_000 }))
    await waitFor(() => assert.equal(opens, 1))
    await connect()
    assert.equal(screen.queryByLabelText('Starting the browser'), null, 'the screen is live')
    await setHidden(true)
    await act(async () => tell({ name: 'Work', run: null, failed: null }))
    await setHidden(false)
    assert.ok(screen.getByText('The browser was closed'))
    assert.equal(opens, 1)
  })

  it('says why the browser was closed when it closed after going unused', async () => {
    renderUi(h(BrowserSurface, { screenWithin: 60_000 }))
    await waitFor(() => assert.equal(opens, 1))
    await connect()
    await setHidden(true)
    await act(async () => tell({ name: 'Work', run: null, failed: null, closedIdle: 20 }))
    await setHidden(false)
    assert.ok(screen.getByText('Closed after going unused · 20 min without use'))
  })
})
