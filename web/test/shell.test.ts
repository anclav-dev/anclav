/* The shell carried over from veil, rendered: the sidebar folds to a rail in
   Settings on a mid-size window and unfolds on request; the width handle is
   the panel's last Tab stop; the bottom row opens Settings; the profiles list
   loads with a visible state; the right click opens our own menu with the
   place's items, never the system one. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'
import { createRef } from 'react'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { AppSidebar } from '../src/app/AppSidebar.tsx'
import { COMPONENTS, OVERVIEW, SETTINGS, type TabItem } from '../src/app/tabs.ts'
import { RAIL_MEDIA } from '../src/features/sidebar-rail/index.ts'
import { ProfilesSection } from '../src/features/profiles/index.ts'
import { ContextMenuHost, useContextItems } from '../src/shared/ui/context-menu.tsx'

const noop = () => {}
const realMatch = window.matchMedia
afterEach(() => { window.matchMedia = realMatch })

/** A window of this width as far as the rail's media query goes. */
function windowOf(width: number) {
  window.matchMedia = ((query: string) => ({
    matches: query === RAIL_MEDIA ? width > 900 && width <= 1440 : false,
    media: query, addEventListener: noop, removeEventListener: noop,
  })) as never
}

const sidebar = (
  tab: 'overview' | 'settings',
  onPick: (id: string) => void = noop,
  bottomTabs: TabItem[] = [SETTINGS],
) => h(AppSidebar, {
  tab, selectedTab: tab, mainTabs: [OVERVIEW], bottomTabs,
  list: h('p', null, 'the profiles'), onPick: item => onPick(item.id), onStep: noop, onHome: noop, onToggleCollapsed: noop,
})

describe('sidebar', () => {
  it('folds to a rail of named icons in Settings on a 1400 px window, and unfolds on request', async () => {
    windowOf(1400)
    renderUi(sidebar('settings'))
    assert.ok(screen.getByRole('button', { name: 'Overview' }))
    assert.ok(screen.getByRole('button', { name: 'Settings' }))
    assert.equal(screen.queryByText('the profiles'), null)
    await userClick(screen.getByRole('button', { name: 'Expand the sidebar' }))
    assert.ok(screen.getByText('the profiles'))
  })
  it('stays whole on the Overview and on a wide window', () => {
    windowOf(1400)
    const view = renderUi(sidebar('overview'))
    assert.ok(screen.getByText('the profiles'))
    windowOf(1600)
    view.rerender(sidebar('settings'))
    assert.ok(screen.getByText('the profiles'))
  })
  it('ends its Tab order with the width handle', () => {
    windowOf(1600)
    const { container } = renderUi(sidebar('overview'))
    const stops = [...container.querySelectorAll<HTMLElement>('button, [href], input, [tabindex]:not([tabindex="-1"])')]
    assert.equal(stops.at(-1)?.getAttribute('aria-label'), 'Sidebar width')
  })
  it('opens Settings directly in one click when it is the only bottom item', async () => {
    windowOf(1600)
    const picked: string[] = []
    const { container } = renderUi(sidebar('overview', id => picked.push(id)))
    assert.equal(container.querySelector('[data-slot="avatar"]'), null)
    await userClick(screen.getByRole('button', { name: 'Settings' }))
    assert.deepEqual(picked, ['settings'])
  })
  it('opens a menu from the bottom row when multiple bottom items exist (dev gallery)', async () => {
    windowOf(1600)
    const picked: string[] = []
    const { container } = renderUi(sidebar('overview', id => picked.push(id), [SETTINGS, COMPONENTS]))
    assert.equal(container.querySelector('[data-slot="avatar"]'), null)
    await userClick(screen.getByRole('button', { name: 'Settings' }))
    const item = await screen.findByRole('menuitem', { name: /Components/ })
    await act(async () => {
      fireEvent.pointerDown(item, { pointerType: 'mouse', button: 0 })
      fireEvent.click(item)
    })
    assert.deepEqual(picked, ['components'])
  })
})

describe('profiles list', () => {
  it('shows a loading state, then the profiles with their state', async () => {
    renderUi(h(ProfilesSection, { selectedId: null, onSelect: noop }))
    assert.ok(screen.getByRole('status', { name: 'Loading profiles' }))
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Client A, Running' })), { timeout: 3000 })
    assert.equal(screen.queryByRole('button', { name: 'New profile' }), null, 'no duplicate + inside ProfilesSection')
  })
})

describe('right click', () => {
  function Place() {
    const ref = createRef<HTMLDivElement>()
    useContextItems(ref, () => [{ label: 'Rename', run: noop }])
    return h('div', { ref }, 'a place with actions')
  }
  it('opens our own menu with the place\'s items and stops the system one', async () => {
    renderUi(h('div', null, h(ContextMenuHost), h(Place)))
    const event = new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 10, clientY: 10 })
    await act(async () => { screen.getByText('a place with actions').dispatchEvent(event) })
    assert.equal(event.defaultPrevented, true)
    assert.ok(await screen.findByRole('menuitem', { name: 'Rename' }))
  })
})
