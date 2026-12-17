/* Hover hints (`shared/ui/hint.tsx`, docs/DESIGN.md §15): one delay for the
   whole window, at once when moving to the next hinted control, the keys at
   the right end, keyboard focus shows them too, menu rows put theirs to the
   side, and a cut text shows its full value only when it is cut. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'
import { act, fireEvent, h, renderUi, screen } from './render.ts'
// After `render.ts`: Base UI checks for a DOM when it loads.
import { Menu as MenuPrimitive } from '@base-ui/react/menu'
import { Button, IconButton } from '../src/shared/ui/button.tsx'
import { FullText, Hint } from '../src/shared/ui/hint.tsx'
import { MenuItem, MenuPopup } from '../src/shared/ui/menu.tsx'
import { HINT_DELAY_MS, HINT_REOPEN_MS } from '../src/shared/ui/tooltip.tsx'

const sleep = (ms: number) => act(() => new Promise<void>(resolve => { setTimeout(resolve, ms) }))
const popup = () => document.querySelector('[data-slot="tooltip-popup"]')
/** Waits, inside React's `act`, until `check` passes or the time is up. */
async function until(check: () => void, timeout = HINT_DELAY_MS * 3): Promise<void> {
  const end = Date.now() + timeout
  for (;;) {
    try { check(); return } catch (error) {
      if (Date.now() > end) throw error
      await sleep(50)
    }
  }
}
const hover = (el: Element) => act(async () => {
  fireEvent.pointerEnter(el, { pointerType: 'mouse' })
  fireEvent.mouseEnter(el)
  fireEvent.mouseMove(el)
})
const leave = (el: Element) => act(async () => {
  fireEvent.pointerLeave(el, { pointerType: 'mouse' })
  fireEvent.mouseLeave(el)
})

describe('hover hints', () => {
  it('open after the shared rest, not at once', async () => {
    assert.ok(HINT_DELAY_MS >= 400 && HINT_DELAY_MS <= 500, 'a rest of 400–500 ms')
    renderUi(h(Hint, { text: 'Turn the machine on' }, h(Button, null, 'Start')))
    await hover(screen.getByRole('button', { name: 'Start' }))
    await sleep(HINT_DELAY_MS / 2)
    assert.equal(popup(), null, 'not yet after half the rest')
    await until(() => assert.match(popup()?.textContent ?? '', /Turn the machine on/))
  })

  it('open at once on the next hinted control right after one closed', async () => {
    renderUi(h('div', null,
      h(Hint, { text: 'First hint' }, h(Button, null, 'One')),
      h(Hint, { text: 'Second hint' }, h(Button, null, 'Two'))))
    const one = screen.getByRole('button', { name: 'One' })
    await hover(one)
    await until(() => assert.ok(popup()))
    await leave(one)
    await hover(screen.getByRole('button', { name: 'Two' }))
    await sleep(Math.min(100, HINT_REOPEN_MS / 2))
    assert.match(popup()?.textContent ?? '', /Second hint/, 'no second wait along a row of controls')
  })

  it('show the keys that do the same at the right end, and the reason on a disabled button', async () => {
    renderUi(h('div', null,
      h(IconButton, { label: 'New terminal', hint: 'Another command line in this machine', shortcut: 'mod+t' }, 'T'),
      h(IconButton, { label: 'Stop', disabled: true, disabledHint: 'The machine is not running' }, 'S')))
    await hover(screen.getByRole('button', { name: 'New terminal' }))
    await until(() => assert.ok(popup()))
    assert.match(popup()?.textContent ?? '', /New terminal.*Another command line/)
    assert.ok(popup()?.querySelector('[data-slot="tooltip-shortcut"]')?.textContent, 'a keycap')
    await leave(screen.getByRole('button', { name: 'New terminal' }))
    const stop = screen.getByRole('button', { name: 'Stop' })
    assert.equal(stop.parentElement?.getAttribute('data-slot'), 'hint-box', 'the box takes the pointer for it')
    await hover(stop.parentElement as Element)
    await until(() => assert.match(popup()?.textContent ?? '', /The machine is not running/))
  })

  it('open on keyboard focus too', async () => {
    renderUi(h(Hint, { text: 'Find a profile by name' }, h(Button, null, 'Search')))
    const button = screen.getByRole('button', { name: 'Search' })
    await act(async () => {
      fireEvent.keyDown(document.body, { key: 'Tab' })
      button.focus()
      fireEvent.focus(button)
    })
    await until(() => assert.match(popup()?.textContent ?? '', /Find a profile by name/))
  })

  it('put a menu row\'s hint to the side of the menu', async () => {
    renderUi(h(MenuPrimitive.Root, { open: true },
      h(MenuPopup, null,
        h(MenuItem, { hint: 'Keeps a folder here in step with the machine' }, 'Sync with this computer…'),
        h(MenuItem, null, 'Rename'))))
    const row = await screen.findByRole('menuitem', { name: 'Sync with this computer…' })
    await hover(row)
    await until(() => assert.ok(popup()))
    assert.match(popup()?.textContent ?? '', /in step with the machine/)
    const positioner = document.querySelector('[data-slot="tooltip-positioner"]')
    assert.match(positioner?.getAttribute('data-side') ?? '', /inline-end|right/, 'beside the menu, not over the next row')
  })

  it('show a cut text\'s full value only when it is cut', async () => {
    renderUi(h('div', null, h(FullText, { text: '/home/user/work/a-very-long-project-name/src/main.rs' })))
    const text = document.querySelector('[data-slot="full-text"]') as HTMLElement
    Object.defineProperty(text, 'clientWidth', { configurable: true, value: 300 })
    Object.defineProperty(text, 'scrollWidth', { configurable: true, value: 300 })
    await hover(text)
    await sleep(HINT_DELAY_MS * 2)
    assert.equal(popup(), null, 'it fits: nothing to show')
    await leave(text)
    Object.defineProperty(text, 'scrollWidth', { configurable: true, value: 600 })
    await hover(text)
    await until(() => assert.match(popup()?.textContent ?? '', /a-very-long-project-name/))
  })
})
