/* Hover hints beyond the mouse (`shared/ui/hint.tsx`, `IconButton`): a
   machine's text in a label shows its hidden characters, a hint that comes
   and goes never remounts its control, and a disabled control's reason or an
   error is the accessible description and opens on keyboard focus. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'
import { act, fireEvent, h, renderUi, screen } from './render.ts'
import { Button, IconButton } from '../src/shared/ui/button.tsx'
import { Hint } from '../src/shared/ui/hint.tsx'
import { ToastProvider } from '../src/shared/ui/toast.tsx'
import { TooltipProvider } from '../src/shared/ui/tooltip.tsx'

const popup = () => document.querySelector('[data-slot="tooltip-popup"]')
const sleep = (ms: number) => act(() => new Promise<void>(resolve => { setTimeout(resolve, ms) }))
async function until(check: () => void, timeout = 2000): Promise<void> {
  const end = Date.now() + timeout
  for (;;) {
    try { check(); return } catch (error) {
      if (Date.now() > end) throw error
      await sleep(50)
    }
  }
}
/** The words `el` names with `aria-describedby`. */
function description(el: Element): string {
  return (el.getAttribute('aria-describedby') ?? '').split(' ').filter(Boolean)
    .map(id => document.getElementById(id)?.textContent ?? '').join(' ')
}
const focusByKeyboard = (el: HTMLElement) => act(async () => {
  fireEvent.keyDown(document.body, { key: 'Tab' })
  el.focus()
  fireEvent.focus(el)
})

describe('hints for every way of using the app', () => {
  it('mark the hidden characters of a machine\'s text in an icon button\'s label', async () => {
    renderUi(h(IconButton, { label: 'Copy path /home/u/\u202Etxt.exe' }, 'C'))
    const button = screen.getByRole('button')
    assert.equal(button.getAttribute('aria-label'), 'Copy path /home/u/[U+202E]txt.exe')
    await focusByKeyboard(button)
    await until(() => assert.match(popup()?.textContent ?? '', /U\+202E/))
    assert.ok(!(popup()?.textContent ?? '').includes('\u202E'), 'the raw override is not in the hint')
  })

  it('keep the control and its focus when its hint comes and goes', async () => {
    /** The same tree `renderUi` makes, with the hint's words `text`. */
    const tree = (text: string) => h(TooltipProvider, null, h(ToastProvider, null,
      h(Hint, { text }, h(Button, null, 'Network'))))
    const view = renderUi(h(Hint, { text: '' }, h(Button, null, 'Network')))
    const before = screen.getByRole('button', { name: 'Network' })
    before.focus()
    view.rerender(tree('Network settings of this profile'))
    const after = screen.getByRole('button', { name: 'Network' })
    assert.ok(after === before, 'the same node')
    assert.ok(document.activeElement === after, 'still focused')
    assert.equal(description(after), 'Network settings of this profile')
    view.rerender(tree(''))
    assert.ok(screen.getByRole('button', { name: 'Network' }) === before, 'the same node again')
  })

  it('let the keyboard and screen readers reach a disabled control\'s reason', async () => {
    renderUi(h('div', null,
      h(Hint, { wrap: true, text: 'Start the machine first' }, h(Button, { disabled: true }, 'Terminal')),
      h(IconButton, { label: 'Stop', disabled: true, disabledHint: 'The machine is not running' }, 'S')))
    const terminal = screen.getByRole('button', { name: 'Terminal' })
    const box = terminal.parentElement as HTMLElement
    assert.equal(box.getAttribute('data-slot'), 'hint-box')
    assert.equal(box.tabIndex, 0, 'the box takes keyboard focus')
    assert.equal(description(box), 'Start the machine first')
    await focusByKeyboard(box)
    await until(() => assert.match(popup()?.textContent ?? '', /Start the machine first/))
    const stopBox = screen.getByRole('button', { name: 'Stop' }).parentElement as HTMLElement
    assert.equal(stopBox.tabIndex, 0)
    assert.equal(description(stopBox), 'The machine is not running')
  })

  it('take no extra stop on the way when the control is enabled', () => {
    renderUi(h(Hint, { wrap: true, text: 'Open a command line' }, h(Button, null, 'Terminal')))
    const terminal = screen.getByRole('button', { name: 'Terminal' })
    assert.equal(terminal.parentElement?.hasAttribute('tabindex'), false)
    assert.equal(description(terminal), 'Open a command line')
  })

  it('give an error line its details as the description, reachable by focus', async () => {
    renderUi(h(Hint, { text: 'The download was cut off: try again' },
      h('span', { tabIndex: 0 }, 'Update failed')))
    const line = screen.getByText('Update failed')
    assert.equal(description(line), 'The download was cut off: try again')
    await focusByKeyboard(line)
    await until(() => assert.match(popup()?.textContent ?? '', /cut off/))
  })
})
