/* The window and panel controls (docs/DESIGN.md §17, «Windows and panels»):
   `HeaderControls` draws «–», «⤢»/«⤡» and «✕» in one fixed order with «✕»
   last; `usePanelEscape` lets Esc close only the top shown panel. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'
import { createRef, useState, type ReactNode } from 'react'

import { act, h, renderUi, screen, userClick } from './render.ts'
import { TerminalDrawer } from '../src/app/TerminalDrawer.tsx'
import { ProfileSettingsView } from '../src/features/profile/ProfileSettingsView.tsx'
import { SubviewHeader } from '../src/features/profile/SubviewHeader.tsx'
import type { ProfileDetail } from '../src/shared/api.ts'
import { Switch } from '../src/shared/ui/switch.tsx'
import { HeaderControls } from '../src/shared/ui/header-controls.tsx'
import { usePanelEscape } from '../src/shared/ui/panel-escape.ts'

const order = (root: ParentNode = document) =>
  [...root.querySelectorAll('[data-header-control]')].map(el => el.getAttribute('data-header-control'))

const escape = () => act(async () => {
  window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }))
})

describe('HeaderControls', () => {
  it('puts the header actions first and «✕» always last', async () => {
    let closes = 0
    renderUi(h(HeaderControls, {
      minimize: { onMinimize: () => {} },
      expand: { expanded: false, onToggle: () => {} },
      onClose: () => { closes += 1 },
    }, h('button', { type: 'button', 'data-own-action': '' }, 'Act')))
    const buttons = [...document.querySelectorAll('[data-header-controls] button')]
    assert.ok(buttons[0]?.hasAttribute('data-own-action'))
    assert.equal(buttons.at(-1)?.getAttribute('data-header-control'), 'close')
    assert.deepEqual(order(), ['minimize', 'expand', 'close'])
    await userClick(screen.getByRole('button', { name: 'Close' }))
    assert.equal(closes, 1)
  })

  it('shows «⤢» to expand and «⤡» to collapse back, with the same icons everywhere', async () => {
    function Panel() {
      const [expanded, setExpanded] = useState(false)
      return h(HeaderControls, { expand: { expanded, onToggle: () => setExpanded(v => !v) }, onClose: () => {} })
    }
    renderUi(h(Panel))
    const expand = screen.getByRole('button', { name: 'Expand' })
    assert.match(expand.innerHTML, /lucide-maximize2|lucide-maximize-2/)
    await userClick(expand)
    const collapse = screen.getByRole('button', { name: 'Collapse to the side panel' })
    assert.match(collapse.innerHTML, /lucide-minimize2|lucide-minimize-2/)
    assert.deepEqual(order(), ['collapse', 'close'])
  })

  it('draws the hairline before the window controls only when asked and when actions precede them', () => {
    const view = renderUi(h(HeaderControls, { divided: true, onClose: () => {} }))
    assert.equal(view.container.querySelector('.border-s'), null, 'no orphan divider without actions')
    view.rerender(h(HeaderControls, { divided: true, onClose: () => {} }, h('span', null, 'x')))
    assert.ok(view.container.querySelector('[data-header-window-controls].border-s'))
  })
})

/** The panel's element lives outside render, as a page's own ref would. */
const panelRefs = new Map<string, ReturnType<typeof createRef<HTMLDivElement>>>()
const panelRef = (name: string) => {
  const known = panelRefs.get(name)
  if (known) return known
  const made = createRef<HTMLDivElement>()
  panelRefs.set(name, made)
  return made
}

function EscPanel({ name, closed, children, hidden = false }: {
  name: string
  closed: string[]
  children?: ReactNode
  hidden?: boolean
}) {
  usePanelEscape(panelRef(name), () => closed.push(name))
  return h('div', { ref: panelRef(name), hidden, 'data-panel': name }, children)
}

describe('usePanelEscape', () => {
  afterEach(() => {
    for (const el of document.querySelectorAll('[data-slot="dialog-popup"]')) el.remove()
  })

  it('closes the innermost shown panel first, one per press', async () => {
    const closed: string[] = []
    renderUi(h(EscPanel, { name: 'settings', closed }, h(EscPanel, { name: 'full-view', closed })))
    await escape()
    assert.deepEqual(closed, ['full-view'])
  })

  it('never closes a panel kept in a hidden page', async () => {
    const closed: string[] = []
    renderUi(h('div', null,
      h(EscPanel, { name: 'shown', closed }),
      h('div', { hidden: true }, h(EscPanel, { name: 'hidden-page', closed }))))
    await escape()
    assert.deepEqual(closed, ['shown'])
  })

  it('leaves Esc to an open popup, to a terminal, and to whoever took it first', async () => {
    const closed: string[] = []
    renderUi(h('div', null,
      h(EscPanel, { name: 'settings', closed }),
      h('div', { 'data-terminal-drawer': '' }, h('input', { 'aria-label': 'shell' }))))
    const popup = document.body.appendChild(document.createElement('div'))
    popup.setAttribute('data-slot', 'dialog-popup')
    await escape()
    assert.deepEqual(closed, [], 'a dialog over the panel takes Esc')
    popup.remove()

    const shell = screen.getByRole('textbox', { name: 'shell' })
    await act(async () => { shell.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })) })
    assert.deepEqual(closed, [], 'a terminal reads Esc itself')

    const taken = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })
    taken.preventDefault()
    await act(async () => { window.dispatchEvent(taken) })
    assert.deepEqual(closed, [])

    await escape()
    assert.deepEqual(closed, ['settings'])
  })

  it('stops listening once the last panel goes', async () => {
    const closed: string[] = []
    const view = renderUi(h(EscPanel, { name: 'only', closed }))
    view.unmount()
    await escape()
    assert.deepEqual(closed, [])
  })
})

describe('migrated headers', () => {
  it('gives profile settings «⤢»/«⤡» then «✕», and no «← Back to hub»', async () => {
    const profile = { id: 'p-hc', name: 'P', location: 'local', runtimeMode: 'vm', components: [] } as unknown as ProfileDetail
    const closes: string[] = []
    function Settings() {
      const [expanded, setExpanded] = useState(false)
      return h(ProfileSettingsView, {
        profile, view: 'network', expanded, onExpandedChange: setExpanded, onSelect: () => {},
        onClose: () => { closes.push('settings') }, children: h('p', null, 'body'),
      })
    }
    const view = renderUi(h(Settings))
    const header = () => view.container.querySelector('[data-profile-settings-header]') as HTMLElement
    assert.deepEqual(order(header()), ['expand', 'close'])
    await userClick(screen.getByRole('button', { name: 'Expand' }))
    assert.deepEqual(order(header()), ['collapse', 'close'])
    assert.equal(screen.queryByRole('button', { name: 'Back to hub' }), null)
    assert.equal([...header().querySelectorAll('button')].at(-1)?.getAttribute('data-header-control'), 'close')
    await escape()
    assert.deepEqual(closes, ['settings'], 'Esc closes the settings panel')
    view.unmount()
  })

  it('puts a full view\'s own controls before its «✕», and Esc closes it before the settings', async () => {
    const closed: string[] = []
    renderUi(h(EscPanel, { name: 'settings', closed }, h(SubviewHeader, {
      icon: null, title: 'Vault', onClose: () => closed.push('vault'),
    }, h(Switch, { 'aria-label': 'Vault', checked: true }))))
    const header = document.querySelector('[data-subview-header]') as HTMLElement
    const last = [...header.querySelectorAll('button, [role="switch"]')].at(-1)
    assert.equal(last?.getAttribute('data-header-control'), 'close')
    assert.equal(screen.queryByRole('button', { name: 'Back' }), null)
    await escape()
    assert.deepEqual(closed, ['vault'])
  })

  it('gives the terminal drawer «⤢»/«⤡» then «✕» at the far right', () => {
    const drawer = (maximized: boolean) => h(TerminalDrawer, {
      profile: 'p-controls',
      terminal: { open: true, maximized, tabs: [1], activeSlot: 1, splitSlot: null, focusedPane: 'primary', nextSlot: 2 },
    })
    const view = renderUi(drawer(false))
    const header = () => view.container.querySelector('[data-terminal-header]') as HTMLElement
    assert.deepEqual(order(header()), ['expand', 'close'])
    assert.equal([...header().querySelectorAll('button')].at(-1)?.getAttribute('aria-label'), 'Hide terminal')
    view.rerender(drawer(true))
    assert.deepEqual(order(header()), ['collapse', 'close'])
    assert.ok(screen.getByRole('button', { name: 'Restore terminal size' }))
    view.unmount()
  })
})
