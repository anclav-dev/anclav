/* Render tests (carried over from veil): render a component as the app does
   and check what the person sees, with Testing Library.

       import { h, renderUi, screen, userClick } from './render.ts'
       renderUi(h(ProfilesSection, props))
       assert.ok(screen.getByText('Profiles'))

   `renderUi` wraps the element in the app's own providers (`main.tsx`)
   and unmounts it after the test. Tests are `.ts`: elements are made with
   `h` (React's `createElement`); components are imported as they are, the
   test resolver compiles their JSX (`test/resolve.mjs`).

   - Import Testing Library only through this module: it must load after the
     DOM exists.
   - Assert on presence with `assert.ok(screen.queryBy…(…))`, not by
     comparing DOM nodes: a failing `assert.equal(node, …)` makes the
     reporter walk the whole DOM. */
import './dom.ts'
import { act, cleanup, fireEvent, render, screen, waitFor, within, type RenderResult } from '@testing-library/react'
import { createElement as h, type ReactNode } from 'react'
import { afterEach } from 'node:test'
import { TooltipProvider } from '../src/shared/ui/tooltip.tsx'
import { ToastProvider } from '../src/shared/ui/toast.tsx'

afterEach(() => cleanup())

export type RenderOptions = {
  /** Extra providers around the element, innermost last. */
  wrap?: (node: ReactNode) => ReactNode
}

/** Render `ui` inside the app's providers. */
export function renderUi(ui: ReactNode, { wrap = node => node }: RenderOptions = {}): RenderResult {
  return render(h(TooltipProvider, null, h(ToastProvider, null, wrap(ui))))
}

/** A click as the person makes it, with React's updates applied. */
export async function userClick(element: Element): Promise<void> {
  await act(async () => { fireEvent.click(element) })
}

/** A press with the mouse: pointer down, then the click. Base UI menus and
 *  select options commit on this pair, not on a bare click. */
export async function userPress(element: Element): Promise<void> {
  await act(async () => {
    fireEvent.pointerDown(element, { pointerType: 'mouse', button: 0 })
    fireEvent.click(element)
  })
}

/** The main words of the hover hint on `element` (`shared/ui/hint.tsx`),
 *  without its grey second line and keycap: the pointer rests on it, the hint
 *  opens, its text is read and the pointer leaves. Empty when none opens. */
export async function hintText(element: Element, timeout = 2000): Promise<string> {
  await act(async () => {
    fireEvent.pointerEnter(element, { pointerType: 'mouse' })
    fireEvent.mouseEnter(element)
    fireEvent.mouseMove(element)
  })
  const end = Date.now() + timeout
  let text = ''
  while (!text && Date.now() < end) {
    await act(() => new Promise<void>(resolve => { setTimeout(resolve, 50) }))
    const popup = document.querySelector('[data-slot="tooltip-popup"][data-open]')?.cloneNode(true)
    if (!(popup instanceof Element)) continue
    popup.querySelectorAll('[data-slot="tooltip-hint"], [data-slot="tooltip-shortcut"]').forEach(part => part.remove())
    text = popup.textContent ?? ''
  }
  await act(async () => {
    fireEvent.pointerLeave(element, { pointerType: 'mouse' })
    fireEvent.mouseLeave(element)
  })
  return text
}

export { act, fireEvent, h, screen, waitFor, within }
