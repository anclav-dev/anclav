/* Hold-Meta keyboard shortcut hints (`shared/lib/shortcut-hints.ts`,
   `shared/ui/shortcut-hint.tsx`): holding Meta alone past the threshold lights
   up `data-shortcut-hints="on"` on `<html>`; fast chords and multi-modifier
   presses never flash; release, blur and visibility changes hide immediately;
   `<ShortcutHint>` stays aria-hidden, tracks live custom keybindings and
   renders nothing when a binding is empty. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'
import { useEffect } from 'react'

import { act, h, renderUi, screen, waitFor } from './render.ts'
import { AccountMenu } from '../src/app/AccountMenu.tsx'
import { ProfileTopBar } from '../src/app/ProfileTopBar.tsx'
import { SidebarToggle } from '../src/app/SidebarToggle.tsx'
import { COMPONENTS, SETTINGS } from '../src/app/tabs.ts'
import { OverviewPage } from '../src/features/profiles/OverviewPage.tsx'
import { SettingsSidebarNav } from '../src/features/settings/components/SettingsSidebarNav.tsx'
import { TrayWindow } from '../src/features/tray/TrayWindow.tsx'
import { isMacPlatform, shortcutLabel } from '../src/shared/lib/keybindings.ts'
import {
  SHORTCUT_HINT_DELAY_MS,
  installShortcutHints,
  useShortcutHints,
} from '../src/shared/lib/shortcut-hints.ts'
import { useKeybindings } from '../src/shared/lib/use-keybindings.ts'
import { ShortcutHint } from '../src/shared/ui/shortcut-hint.tsx'

function keyDown(init: KeyboardEventInit) {
  window.dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, cancelable: true, ...init }))
}

function keyUp(init: KeyboardEventInit) {
  window.dispatchEvent(new KeyboardEvent('keyup', { bubbles: true, cancelable: true, ...init }))
}

describe('shortcut hints state machine', () => {
  let dispose: (() => void) | null = null

  afterEach(() => {
    dispose?.()
    dispose = null
    delete document.documentElement.dataset.shortcutHints
  })

  it('sets data-shortcut-hints="on" after holding Meta for >= 260ms', t => {
    t.mock.timers.enable({ apis: ['setTimeout'] })
    dispose = installShortcutHints({ isMac: true })

    keyDown({ key: 'Meta', metaKey: true })
    t.mock.timers.tick(SHORTCUT_HINT_DELAY_MS - 1)
    assert.equal(document.documentElement.dataset.shortcutHints, undefined)

    t.mock.timers.tick(1)
    assert.equal(document.documentElement.dataset.shortcutHints, 'on')
  })

  it('never flashes on a quick Meta + k chord released before 260ms', t => {
    t.mock.timers.enable({ apis: ['setTimeout'] })
    dispose = installShortcutHints({ isMac: true })

    keyDown({ key: 'Meta', metaKey: true })
    t.mock.timers.tick(60)
    keyDown({ key: 'k', code: 'KeyK', metaKey: true })
    keyUp({ key: 'k', code: 'KeyK', metaKey: true })
    t.mock.timers.tick(SHORTCUT_HINT_DELAY_MS * 2)
    assert.equal(document.documentElement.dataset.shortcutHints, undefined)

    keyUp({ key: 'Meta', metaKey: false })
    assert.equal(document.documentElement.dataset.shortcutHints, undefined)
  })

  it('never flashes when Meta alone is tapped and released before 260ms', t => {
    t.mock.timers.enable({ apis: ['setTimeout'] })
    dispose = installShortcutHints({ isMac: true })

    keyDown({ key: 'Meta', metaKey: true })
    t.mock.timers.tick(SHORTCUT_HINT_DELAY_MS - 20)
    keyUp({ key: 'Meta', metaKey: false })
    t.mock.timers.tick(SHORTCUT_HINT_DELAY_MS)
    assert.equal(document.documentElement.dataset.shortcutHints, undefined)
  })

  it('hides immediately on Meta keyup, window blur, or visibilitychange', t => {
    t.mock.timers.enable({ apis: ['setTimeout'] })
    dispose = installShortcutHints({ isMac: true })

    // 1. Hide on Meta keyup, and dismiss immediately when a chord key is pressed while shown.
    keyDown({ key: 'Meta', metaKey: true })
    t.mock.timers.tick(SHORTCUT_HINT_DELAY_MS)
    assert.equal(document.documentElement.dataset.shortcutHints, 'on')
    keyUp({ key: 'Meta', metaKey: false })
    assert.equal(document.documentElement.dataset.shortcutHints, undefined)

    keyDown({ key: 'Meta', metaKey: true })
    t.mock.timers.tick(SHORTCUT_HINT_DELAY_MS)
    assert.equal(document.documentElement.dataset.shortcutHints, 'on')
    keyDown({ key: 'b', code: 'KeyB', metaKey: true })
    assert.equal(document.documentElement.dataset.shortcutHints, undefined)
    keyUp({ key: 'Meta', metaKey: false })
    assert.equal(document.documentElement.dataset.shortcutHints, undefined)

    // 2. Hide on window blur.
    keyDown({ key: 'Meta', metaKey: true })
    t.mock.timers.tick(SHORTCUT_HINT_DELAY_MS)
    assert.equal(document.documentElement.dataset.shortcutHints, 'on')
    window.dispatchEvent(new Event('blur'))
    assert.equal(document.documentElement.dataset.shortcutHints, undefined)

    // 3. Hide on document visibilitychange.
    keyDown({ key: 'Meta', metaKey: true })
    t.mock.timers.tick(SHORTCUT_HINT_DELAY_MS)
    assert.equal(document.documentElement.dataset.shortcutHints, 'on')
    document.dispatchEvent(new Event('visibilitychange'))
    assert.equal(document.documentElement.dataset.shortcutHints, undefined)
  })

  it('does not trigger when Meta is combined with Ctrl, Alt, or Shift', t => {
    t.mock.timers.enable({ apis: ['setTimeout'] })
    dispose = installShortcutHints({ isMac: true })

    keyDown({ key: 'Meta', metaKey: true, ctrlKey: true })
    t.mock.timers.tick(SHORTCUT_HINT_DELAY_MS * 2)
    assert.equal(document.documentElement.dataset.shortcutHints, undefined)
    keyUp({ key: 'Meta', ctrlKey: true })

    keyDown({ key: 'Meta', metaKey: true, altKey: true })
    t.mock.timers.tick(SHORTCUT_HINT_DELAY_MS * 2)
    assert.equal(document.documentElement.dataset.shortcutHints, undefined)
    keyUp({ key: 'Meta', altKey: true })

    keyDown({ key: 'Meta', metaKey: true, shiftKey: true })
    t.mock.timers.tick(SHORTCUT_HINT_DELAY_MS * 2)
    assert.equal(document.documentElement.dataset.shortcutHints, undefined)
    keyUp({ key: 'Meta', shiftKey: true })

    // Pressing Ctrl/Alt right after Meta cancels pending timer before reveal.
    keyDown({ key: 'Meta', metaKey: true })
    t.mock.timers.tick(80)
    keyDown({ key: 'Alt', metaKey: true, altKey: true })
    t.mock.timers.tick(SHORTCUT_HINT_DELAY_MS * 2)
    assert.equal(document.documentElement.dataset.shortcutHints, undefined)
  })

  it('keeps hints visible when Shift is pressed after reveal and dismisses on chord key', t => {
    t.mock.timers.enable({ apis: ['setTimeout'] })
    dispose = installShortcutHints({ isMac: true })

    keyDown({ key: 'Meta', metaKey: true })
    t.mock.timers.tick(SHORTCUT_HINT_DELAY_MS)
    assert.equal(document.documentElement.dataset.shortcutHints, 'on')

    keyDown({ key: 'Shift', metaKey: true, shiftKey: true })
    assert.equal(document.documentElement.dataset.shortcutHints, 'on')
    keyUp({ key: 'Shift', metaKey: true, shiftKey: false })
    assert.equal(document.documentElement.dataset.shortcutHints, 'on')
    keyDown({ key: 'f', code: 'KeyF', metaKey: true, shiftKey: true })
    assert.equal(document.documentElement.dataset.shortcutHints, undefined)

    keyUp({ key: 'Meta', metaKey: false })
    assert.equal(document.documentElement.dataset.shortcutHints, undefined)
  })

  it('self-heals a missed Meta keyup on a subsequent key or pointer event without metaKey', t => {
    t.mock.timers.enable({ apis: ['setTimeout'] })
    dispose = installShortcutHints({ isMac: true })

    // 1. Keydown with metaKey: false hides stuck hints.
    keyDown({ key: 'Meta', metaKey: true })
    t.mock.timers.tick(SHORTCUT_HINT_DELAY_MS)
    assert.equal(document.documentElement.dataset.shortcutHints, 'on')
    keyDown({ key: 'a', code: 'KeyA', metaKey: false })
    assert.equal(document.documentElement.dataset.shortcutHints, undefined)

    // 2. Keyup with metaKey: false hides stuck hints.
    keyDown({ key: 'Meta', metaKey: true })
    t.mock.timers.tick(SHORTCUT_HINT_DELAY_MS)
    assert.equal(document.documentElement.dataset.shortcutHints, 'on')
    keyUp({ key: 'Shift', metaKey: false })
    assert.equal(document.documentElement.dataset.shortcutHints, undefined)

    // 3. Pointerdown with metaKey: false hides stuck hints; metaKey: true keeps them.
    keyDown({ key: 'Meta', metaKey: true })
    t.mock.timers.tick(SHORTCUT_HINT_DELAY_MS)
    assert.equal(document.documentElement.dataset.shortcutHints, 'on')
    window.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, metaKey: true }))
    assert.equal(document.documentElement.dataset.shortcutHints, 'on')
    window.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, metaKey: false }))
    assert.equal(document.documentElement.dataset.shortcutHints, undefined)
  })

  it('uses Control (not Meta) on Windows and Linux so hints never conflict with the Start Menu', t => {
    t.mock.timers.enable({ apis: ['setTimeout'] })
    dispose = installShortcutHints({ isMac: false })

    // Holding Meta on Windows/Linux must never show shortcut hints.
    keyDown({ key: 'Meta', metaKey: true })
    t.mock.timers.tick(SHORTCUT_HINT_DELAY_MS * 2)
    assert.equal(document.documentElement.dataset.shortcutHints, undefined)
    keyUp({ key: 'Meta', metaKey: false })

    // Holding Control alone past threshold lights up hints; keyup hides them.
    keyDown({ key: 'Control', ctrlKey: true })
    t.mock.timers.tick(SHORTCUT_HINT_DELAY_MS - 1)
    assert.equal(document.documentElement.dataset.shortcutHints, undefined)
    t.mock.timers.tick(1)
    assert.equal(document.documentElement.dataset.shortcutHints, 'on')
    keyUp({ key: 'Control', ctrlKey: false })
    assert.equal(document.documentElement.dataset.shortcutHints, undefined)

    // Fast Ctrl+K chord cancels pending reveal.
    keyDown({ key: 'Control', ctrlKey: true })
    t.mock.timers.tick(60)
    keyDown({ key: 'k', code: 'KeyK', ctrlKey: true })
    t.mock.timers.tick(SHORTCUT_HINT_DELAY_MS * 2)
    assert.equal(document.documentElement.dataset.shortcutHints, undefined)
    keyUp({ key: 'Control', ctrlKey: false })

    // Self-heals missed Control keyup via pointerdown without ctrlKey.
    keyDown({ key: 'Control', ctrlKey: true })
    t.mock.timers.tick(SHORTCUT_HINT_DELAY_MS)
    assert.equal(document.documentElement.dataset.shortcutHints, 'on')
    window.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, ctrlKey: true }))
    assert.equal(document.documentElement.dataset.shortcutHints, 'on')
    window.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, ctrlKey: false }))
    assert.equal(document.documentElement.dataset.shortcutHints, undefined)
  })

  it('ignores repeated hold-key keydown events and cleans up on hook unmount', t => {
    t.mock.timers.enable({ apis: ['setTimeout'] })
    const mac = isMacPlatform()
    const hold = mac ? { key: 'Meta', metaKey: true } : { key: 'Control', ctrlKey: true }
    function Root() {
      useShortcutHints()
      return null
    }
    const view = renderUi(h(Root))

    keyDown({ ...hold, repeat: true })
    t.mock.timers.tick(SHORTCUT_HINT_DELAY_MS * 2)
    assert.equal(document.documentElement.dataset.shortcutHints, undefined)

    keyDown(hold)
    t.mock.timers.tick(SHORTCUT_HINT_DELAY_MS)
    assert.equal(document.documentElement.dataset.shortcutHints, 'on')

    view.unmount()
    assert.equal(document.documentElement.dataset.shortcutHints, undefined)
  })
})

describe('<ShortcutHint>', () => {
  let resetBindings: (() => void) | null = null

  afterEach(async () => {
    if (resetBindings) {
      await act(async () => { resetBindings?.() })
      resetBindings = null
    }
  })

  it('renders live binding text with aria-hidden="true" and updates on custom rebinding', async () => {
    let saveRef: ((next: Record<string, string>) => void) | null = null
    const registerSave = (fn: (next: Record<string, string>) => void) => { saveRef = fn }
    function Harness() {
      const { save } = useKeybindings()
      useEffect(() => { registerSave(save) }, [save])
      return h('div', null,
        h(ShortcutHint, { action: 'sidebar.toggle', placement: 'overlay-bottom' }),
        h(ShortcutHint, { shortcut: 'mod+3', placement: 'overlay-right' }),
      )
    }
    resetBindings = () => { saveRef?.({}) }

    const { container } = renderUi(h(Harness))
    const hints = () => [...container.querySelectorAll<HTMLElement>('[data-slot="shortcut-hint"]')]

    const mac = isMacPlatform()
    assert.equal(hints().length, 2)
    assert.equal(hints()[0].textContent, shortcutLabel('mod+b', mac))
    assert.equal(hints()[0].getAttribute('aria-hidden'), 'true')
    assert.equal(hints()[0].dataset.placement, 'overlay-bottom')
    assert.equal(hints()[1].textContent, shortcutLabel('mod+3', mac))
    assert.equal(hints()[1].getAttribute('aria-hidden'), 'true')

    // Rebind sidebar.toggle live -> hint text updates immediately.
    await act(async () => { saveRef?.({ 'sidebar.toggle': 'mod+shift+l' }) })
    assert.equal(hints()[0].textContent, shortcutLabel('mod+shift+l', mac))

    // Clear sidebar.toggle binding -> hint renders nothing.
    await act(async () => { saveRef?.({ 'sidebar.toggle': '' }) })
    assert.equal(hints().length, 1)
    assert.equal(hints()[0].textContent, shortcutLabel('mod+3', mac))
  })

  it('renders nothing when binding, shortcut, or keys is empty', () => {
    const { container } = renderUi(h('div', null,
      h(ShortcutHint, { keys: '' }),
      h(ShortcutHint, { shortcut: '' }),
      h(ShortcutHint, { action: 'unknown.action' }),
    ))
    assert.equal(container.querySelector('[data-slot="shortcut-hint"]'), null)
  })
})

describe('chrome has no always-visible static shortcuts', () => {
  const staticKbds = (root: ParentNode) =>
    [...root.querySelectorAll('kbd:not([data-slot="shortcut-hint"])')]

  it('AccountMenu, SidebarToggle, SettingsSidebarNav, and TrayWindow omit static kbd badges', () => {
    const noop = () => {}
    const { container } = renderUi(h('div', null,
      h(AccountMenu, { items: [SETTINGS], selectedTab: null, onPick: noop }),
      h(AccountMenu, { items: [SETTINGS, COMPONENTS], selectedTab: null, onPick: noop }),
      h(SidebarToggle, { collapsed: false, onToggle: noop }),
      h(SettingsSidebarNav, { active: 'general', onPick: noop }),
      h(TrayWindow),
    ))
    assert.deepEqual(staticKbds(container), [])
    assert.ok(container.querySelectorAll('[data-slot="shortcut-hint"]').length >= 3)
  })

  it('ProfileTopBar and OverviewPage keep hold-Meta ShortcutHint overlays without static Kbd labels', async () => {
    const noop = () => {}
    const { container } = renderUi(h('div', null,
      h(ProfileTopBar, { profileId: 'personal' }),
      h(OverviewPage, { onOpen: noop, onNew: noop, onSwitcher: noop }),
    ))
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Go to a profile' })), { timeout: 3000 })
    assert.deepEqual(staticKbds(container), [])
    assert.ok(screen.getByRole('button', { name: 'Go to a profile' }).querySelector('[data-slot="shortcut-hint"]'))
  })
})
