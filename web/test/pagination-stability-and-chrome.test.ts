/* Pagination stability (`PaginatedBody` + `PaginationBar` scroll anchoring),
   proxy library pagination (`ProxyLibrarySection`), detached window titlebar
   alignment (`BrowserWindow`, `ProcessWindow`, `desktop.css`), and toast text
   wrapping alongside action buttons (`shared/ui/toast.tsx`). */
import { strict as assert } from 'node:assert'
import { readFileSync } from 'node:fs'
import { afterEach, describe, it } from 'node:test'
import { useState } from 'react'

import { act, fireEvent, h, renderUi, screen, userClick } from './render.ts'
import { BrowserWindow } from '../src/features/browser/BrowserWindow.tsx'
import { ProcessWindow } from '../src/features/profile/ProcessWindow.tsx'
import { ProxyLibrarySection } from '../src/features/settings/components/ProxyLibrarySection.tsx'
import { api, type CoreApi, type SavedProxyView } from '../src/shared/api.ts'
import { paginationTokens, slicePage } from '../src/shared/lib/pagination.ts'
import { PaginatedBody, PaginationBar } from '../src/shared/ui/pagination.tsx'
import { showToast } from '../src/shared/ui/toast.tsx'

const originalApi: Partial<CoreApi> = {
  listProxies: api.listProxies,
  onProxyCheck: api.onProxyCheck,
  parseProxyLine: api.parseProxyLine,
  probeProxyProtocol: api.probeProxyProtocol,
  saveProxy: api.saveProxy,
  deleteProxy: api.deleteProxy,
  browserOpen: api.browserOpen,
  browserState: api.browserState,
  onBrowserState: api.onBrowserState,
  onBrowserPage: api.onBrowserPage,
  processWindowProfile: api.processWindowProfile,
  onProfiles: api.onProfiles,
}

afterEach(() => { Object.assign(api, originalApi) })

function makeProxy(index: number): SavedProxyView {
  return {
    id: `px-${index}`,
    name: `Proxy ${String(index).padStart(2, '0')}`,
    kind: index % 2 === 0 ? 'http' : 'socks5',
    endpoint: `198.51.100.${index}:8080`,
    hasPassword: false,
    names: 'proxy',
    profileCount: 0,
    profiles: [],
  }
}

describe('pagination scroll and height stability', () => {
  it('locks full-page minHeight across short last pages and clears on resetKey or single page', async () => {
    const allItems = Array.from({ length: 12 }, (_, i) => `Row ${i + 1}`)
    let bodyHeight = 260

    function Harness() {
      const [items, setItems] = useState(allItems)
      const [resetKey, setResetKey] = useState('p1')
      const [page, setPage] = useState(1)
      const sliced = slicePage(items, page, 5)
      return h('div', null,
        h('button', { type: 'button', onClick: () => setResetKey('p2') }, 'Switch key'),
        h('button', { type: 'button', onClick: () => { setItems(allItems.slice(0, 3)); setResetKey('p1') } }, 'Shrink list'),
        h(PaginatedBody, {
          active: sliced.totalPages > 1,
          isFullPage: sliced.items.length === 5,
          page: sliced.page,
          resetKey,
        }, sliced.items.map(item => h('div', { key: item }, item))),
        h(PaginationBar, {
          page: sliced.page,
          totalPages: sliced.totalPages,
          from: sliced.from,
          to: sliced.to,
          total: items.length,
          label: 'Test pages',
          onPage: setPage,
        }),
      )
    }

    const origRect = HTMLElement.prototype.getBoundingClientRect
    HTMLElement.prototype.getBoundingClientRect = function rect() {
      if (this.getAttribute('data-slot') === 'paginated-body') {
        return { top: 0, bottom: bodyHeight, left: 0, right: 400, width: 400, height: bodyHeight, x: 0, y: 0, toJSON: () => ({}) } as DOMRect
      }
      return origRect.call(this)
    }
    try {
      const view = renderUi(h(Harness))
      const body = view.container.querySelector('[data-slot="paginated-body"]') as HTMLElement
      assert.equal(body.style.minHeight, '260px', 'remembers full-page height on page 1')

      // Switch to short last page (2 items): minHeight stays locked at 260px.
      bodyHeight = 104
      await userClick(screen.getByRole('button', { name: 'Page 3' }))
      assert.ok(screen.getByText('11–12 / 12'))
      assert.equal(body.style.minHeight, '260px', 'short last page never collapses container')

      // Change resetKey -> clears locked height; returning to a full page re-measures cleanly.
      bodyHeight = 180
      await userClick(screen.getByRole('button', { name: 'Switch key' }))
      assert.equal(body.style.minHeight, '', 'resetKey clears previous height when on non-full page')
      await userClick(screen.getByRole('button', { name: 'Page 1' }))
      assert.equal(body.style.minHeight, '180px', 're-measures fresh full-page height under new resetKey')

      // Shrink list to a single page -> clears minHeight completely.
      await userClick(screen.getByRole('button', { name: 'Shrink list' }))
      assert.equal(body.style.minHeight, '')
    } finally {
      HTMLElement.prototype.getBoundingClientRect = origRect
    }
  })

  it('suspends height lock while rows are expanded and re-measures when container width changes', async () => {
    const allItems = Array.from({ length: 12 }, (_, i) => `Row ${i + 1}`)
    let bodyWidth = 400
    let bodyHeight = 240

    function ExpandableHarness() {
      const [page, setPage] = useState(1)
      const [expanded, setExpanded] = useState(false)
      const sliced = slicePage(allItems, page, 5)
      return h('div', null,
        h('button', { type: 'button', onClick: () => setExpanded(v => !v) }, expanded ? 'Collapse' : 'Expand'),
        h(PaginatedBody, {
          active: sliced.totalPages > 1,
          isFullPage: sliced.items.length === 5,
          suspendLock: expanded,
          page: sliced.page,
          resetKey: 'exp',
        }, sliced.items.map(item => h('div', { key: item }, item))),
        h(PaginationBar, {
          page: sliced.page,
          totalPages: sliced.totalPages,
          from: sliced.from,
          to: sliced.to,
          total: allItems.length,
          label: 'Expand test pages',
          onPage: setPage,
        }),
      )
    }

    const origRect = HTMLElement.prototype.getBoundingClientRect
    HTMLElement.prototype.getBoundingClientRect = function rect() {
      if (this.getAttribute('data-slot') === 'paginated-body') {
        return { top: 0, bottom: bodyHeight, left: 0, right: bodyWidth, width: bodyWidth, height: bodyHeight, x: 0, y: 0, toJSON: () => ({}) } as DOMRect
      }
      return origRect.call(this)
    }
    try {
      const view = renderUi(h(ExpandableHarness))
      const body = view.container.querySelector('[data-slot="paginated-body"]') as HTMLElement
      assert.equal(body.style.minHeight, '240px')

      // Expand a row (height grows to 460px), turn page, return, and collapse:
      // minHeight must remain 240px, never ratcheting to 460px.
      bodyHeight = 460
      await userClick(screen.getByRole('button', { name: 'Expand' }))
      await userClick(screen.getByRole('button', { name: 'Page 2' }))
      assert.equal(body.style.minHeight, '240px', 'expanded row height is not locked on page turn')
      await userClick(screen.getByRole('button', { name: 'Page 1' }))
      bodyHeight = 240
      await userClick(screen.getByRole('button', { name: 'Collapse' }))
      assert.equal(body.style.minHeight, '240px', 'collapsing returns cleanly without stale tall lock')

      // Container widens -> rows get shorter (190px): width change re-measures down cleanly.
      bodyWidth = 720
      bodyHeight = 190
      await userClick(screen.getByRole('button', { name: 'Page 2' }))
      assert.equal(body.style.minHeight, '190px', 'container width change resets stale tall minHeight')
    } finally {
      HTMLElement.prototype.getBoundingClientRect = origRect
    }
  })

  it('keeps constant token count and slot width across all pages when totalPages > 5', () => {
    for (const total of [6, 7, 8, 10, 25]) {
      const expectedLen = Math.min(total, 7)
      for (let p = 1; p <= total; p++) {
        assert.equal(paginationTokens(p, total).length, expectedLen, `total=${total} page=${p}`)
      }
    }
    renderUi(h(PaginationBar, {
      page: 5,
      totalPages: 10,
      from: 41,
      to: 50,
      total: 100,
      label: 'Fixed width pages',
      onPage: () => {},
    }))
    const nav = screen.getByRole('navigation', { name: 'Fixed width pages' })
    const buttons = [...nav.querySelectorAll('button')]
    // Previous + 5 numbered buttons + Next = 7 buttons, plus 2 ellipses = 7 fixed middle slots.
    assert.equal(buttons.length, 7)
    assert.equal(nav.querySelectorAll('span[aria-hidden="true"]').length, 2)
    assert.ok(screen.getByRole('button', { name: 'Page 5' }).className.includes('min-w-7'))
  })

  it('adjusts the nearest scroll parent synchronously when PaginationBar shifts vertically', async () => {
    const geom = { barTop: 500 }
    const shiftBarUp = () => { geom.barTop = 440 }

    function ScrollHarness() {
      const [page, setPage] = useState(1)
      return h('div', { 'data-scroller': '', style: { overflowY: 'auto', height: '300px' } },
        h(PaginationBar, {
          page,
          totalPages: 3,
          from: (page - 1) * 5 + 1,
          to: page * 5,
          total: 15,
          label: 'Scroll test pages',
          onPage: next => {
            shiftBarUp()
            setPage(next)
          },
        }),
      )
    }

    const origRect = HTMLElement.prototype.getBoundingClientRect
    HTMLElement.prototype.getBoundingClientRect = function rect() {
      if (this.getAttribute('data-slot') === 'pagination-bar') {
        return { top: geom.barTop, bottom: geom.barTop + 40, left: 0, right: 400, width: 400, height: 40, x: 0, y: geom.barTop, toJSON: () => ({}) } as DOMRect
      }
      return origRect.call(this)
    }
    try {
      const view = renderUi(h(ScrollHarness))
      const scroller = view.container.querySelector('[data-scroller]') as HTMLElement
      Object.defineProperty(scroller, 'scrollHeight', { value: 1200, configurable: true })
      Object.defineProperty(scroller, 'clientHeight', { value: 300, configurable: true })
      scroller.scrollTop = 200

      await userClick(screen.getByRole('button', { name: 'Next page' }))
      assert.equal(scroller.scrollTop, 140, 'scrollTop shifts by newTop - prevTop (-60) to keep buttons anchored')
    } finally {
      HTMLElement.prototype.getBoundingClientRect = origRect
    }
  })
})

describe('ProxyLibrarySection pagination', () => {
  it('paginates saved proxies, resets on filter change, and reveals newly added proxies', async () => {
    const proxies = Array.from({ length: 23 }, (_, i) => makeProxy(i + 1))
    api.listProxies = async () => proxies
    api.onProxyCheck = () => () => {}
    api.parseProxyLine = async () => ({ endpoint: '198.51.100.99:8080' })
    api.probeProxyProtocol = async () => ({ result: 'http', fromScheme: false })
    api.saveProxy = async input => ({
      id: 'px-24',
      name: 'Proxy 24',
      kind: input.kind,
      endpoint: input.endpoint,
      hasPassword: false,
      names: 'proxy',
      profileCount: 0,
      profiles: [],
    })

    const view = renderUi(h(ProxyLibrarySection))
    assert.ok(await screen.findByText('1–8 / 23'))
    assert.ok(screen.getByText('Proxy 01'))
    assert.equal(screen.queryByText('Proxy 09'), null)
    const body = view.container.querySelector('[data-slot="paginated-body"]') as HTMLElement
    assert.ok(body)
    // FoldRows sitting between the filter bar and pagination bar must not round mid-card corners.
    const firstRow = body.firstElementChild as HTMLElement
    const lastRow = body.lastElementChild as HTMLElement
    assert.ok(!firstRow.className.includes('first:rounded-t-2xl'), 'no top corner rounding below filter bar')
    assert.ok(!lastRow.className.includes('last:rounded-b-2xl'), 'no bottom corner rounding above pagination bar')

    // Jump to last page (7 rows: 17..23).
    await userClick(screen.getByRole('button', { name: 'Page 3' }))
    assert.ok(screen.getByText('17–23 / 23'))
    assert.ok(screen.getByText('Proxy 23'))
    assert.equal(screen.queryByText('Proxy 01'), null)

    // Filtering resets back to page 1 (9 matches still paginate at 8 per page; narrow filter hides pagination).
    fireEvent.change(screen.getByLabelText('Filter proxies'), { target: { value: 'Proxy 0' } })
    assert.ok(screen.getByText('1–8 / 9'))
    assert.ok(screen.getByText('Proxy 01'))
    assert.equal(screen.queryByText('Proxy 09'), null)
    fireEvent.change(screen.getByLabelText('Filter proxies'), { target: { value: 'Proxy 2' } })
    assert.ok(screen.getByText('Proxy 20'))
    assert.equal(screen.queryByRole('navigation', { name: 'Proxy pages' }), null)

    // Clearing filter returns to page 1; adding a 24th proxy jumps to page 3 where it lives.
    fireEvent.change(screen.getByLabelText('Filter proxies'), { target: { value: '' } })
    assert.ok(screen.getByText('1–8 / 23'))
    await userClick(screen.getByRole('button', { name: 'Add proxy' }))
    fireEvent.change(screen.getByLabelText('Paste a proxy line'), { target: { value: '198.51.100.99:8080' } })
    await userClick(screen.getByRole('button', { name: 'Add' }))
    assert.ok(await screen.findByText('Proxy 24'))
    assert.ok(screen.getByText('17–24 / 24'))
  })
})

describe('detached window titlebar alignment and toast wrapping', () => {
  it('uses the fixed 34px detached topbar height token and macOS traffic-light inset on detached windows', () => {
    api.browserOpen = async () => ({ screen: [1920, 1080], avail: [1920, 1080], window: [0, 0, 1280, 800] })
    api.browserState = async () => ({ id: 'client-a', name: 'Client A', run: null, failed: null })
    api.onBrowserState = () => () => {}
    api.onBrowserPage = () => () => {}
    api.processWindowProfile = async () => ({ id: 'client-a', name: 'Client A', state: 'stopped' })
    api.onProfiles = () => () => {}

    const bw = renderUi(h(BrowserWindow, { screenWithin: 60_000 }))
    const browserBar = bw.container.querySelector('[data-browser-window-titlebar]') as HTMLElement
    assert.ok(browserBar.className.includes('h-(--detached-topbar-height)'), 'BrowserWindow titlebar uses 34px token')
    assert.ok(!browserBar.className.includes('h-11'), 'BrowserWindow titlebar must not use rem-scaled h-11')
    bw.unmount()

    const pw = renderUi(h(ProcessWindow))
    const processBar = pw.container.querySelector('[data-process-window-titlebar]') as HTMLElement
    assert.ok(processBar.className.includes('h-(--detached-topbar-height)'), 'ProcessWindow titlebar uses 34px token')
    assert.ok(!processBar.className.includes('h-11'), 'ProcessWindow titlebar must not use rem-scaled h-11')
    pw.unmount()

    const browserMain = readFileSync(new URL('../src/browser-main.tsx', import.meta.url), 'utf8')
    const processesMain = readFileSync(new URL('../src/processes-main.tsx', import.meta.url), 'utf8')
    const desktopCss = readFileSync(new URL('../src/styles/desktop.css', import.meta.url), 'utf8')
    assert.match(browserMain, /\bmarkDesktop\(\)/)
    assert.match(processesMain, /\bmarkDesktop\(\)/)
    assert.ok(processesMain.includes('h-(--detached-topbar-height)'))
    assert.match(desktopCss, /html\[data-desktop="mac"\]:not\(\[data-fullscreen\]\)\s+\[data-browser-window-titlebar\][\s\S]*var\(--desktop-traffic-lights-inset\)/)
  })

  it('wraps long toast text cleanly beside an action button without wasted corner padding', async () => {
    renderUi(h('div'))
    let clicked = 0
    await act(async () => {
      showToast(
        'Server helper is outdated — open Settings → Integrations → Remote servers to update it.',
        'error',
        { label: 'Open Remote servers', onClick: () => { clicked += 1 } },
      )
    })

    const title = await screen.findByText(/Server helper is outdated/)
    const action = screen.getByRole('button', { name: 'Open Remote servers' })
    const content = action.parentElement as HTMLElement
    assert.ok(content.className.includes('flex-wrap'), 'toast content wraps action onto next line when needed')
    assert.ok(title.className.includes('flex-1') && title.className.includes('wrap-break-word'))
    assert.ok(!title.parentElement?.className.includes('pr-6'), 'no wasted pr-6 squeezing toast text')
    assert.ok(!action.className.includes('me-5'), 'no wasted me-5 squeezing toast action')
    assert.ok(action.className.includes('ms-auto'))

    await userClick(action)
    assert.equal(clicked, 1)
  })
})
