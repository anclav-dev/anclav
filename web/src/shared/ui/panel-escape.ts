/* Esc closes the top panel (docs/DESIGN.md §17, «Windows and panels»): every
   open panel registers here with its element; one key listener closes the
   innermost shown one — a full view inside profile settings before the
   settings themselves. Esc is left alone while a popup (dialog, menu, select…)
   is open over it, while it was already taken, while text is being composed,
   and inside a terminal, whose programs read Esc themselves. A panel kept
   mounted in a hidden page (`[hidden]`) never takes it. A panel that is a
   place to type in (the Explorer, whose files are edited in it) leaves Esc
   to a text field or an editor that has the focus (`leaveText`). */
import { useEffect, useRef, type RefObject } from 'react'

import { isTyping } from '~/shared/lib/keybindings'

type Entry = { el: RefObject<HTMLElement | null>; close: () => void; leaveText: boolean }

const NESTED_POPUP_SELECTOR = [
  '[data-slot="dialog-popup"]',
  '[data-slot="alert-dialog-popup"]',
  '[data-slot="menu-popup"]',
  '[data-slot="popover-popup"]',
  '[data-slot="select-popup"]',
  '[data-slot="combobox-popup"]',
].join(', ')

/** Places whose own programs read Esc. */
const OWN_ESCAPE_SELECTOR = '[data-terminal-drawer]'

const entries: Entry[] = []

function hasOpenNestedPopup(): boolean {
  for (const el of document.querySelectorAll(NESTED_POPUP_SELECTOR)) {
    if (!el.hasAttribute('data-closed') && !el.hasAttribute('hidden')) return true
  }
  return false
}

/** The innermost shown panel; of two side by side, the one opened last. */
export function topPanel<T extends { el: RefObject<HTMLElement | null> }>(list: readonly T[]): T | null {
  const shown = list.filter(e => e.el.current !== null && !e.el.current.closest('[hidden]'))
  const innermost = shown.filter(e => !shown.some(o => o !== e && e.el.current?.contains(o.el.current ?? null)))
  return innermost.at(-1) ?? null
}

function onKeyDown(e: KeyboardEvent) {
  if (e.key !== 'Escape' || e.defaultPrevented || e.isComposing) return
  if (e.target instanceof Element && e.target.closest(OWN_ESCAPE_SELECTOR)) return
  if (hasOpenNestedPopup()) return
  const top = topPanel(entries)
  if (!top) return
  if (top.leaveText && isTyping(e.target)) return
  e.preventDefault()
  top.close()
}

/** Esc closes this panel while it is the top one; `el` is the panel's element.
 *  `leaveText`: not while the focus is in a text field or an editor. */
export function usePanelEscape(
  el: RefObject<HTMLElement | null>,
  onClose: () => void,
  { leaveText = false }: { leaveText?: boolean } = {},
) {
  const close = useRef(onClose)
  useEffect(() => { close.current = onClose })
  useEffect(() => {
    const entry: Entry = { el, close: () => close.current(), leaveText }
    if (entries.length === 0) window.addEventListener('keydown', onKeyDown)
    entries.push(entry)
    return () => {
      entries.splice(entries.indexOf(entry), 1)
      if (entries.length === 0) window.removeEventListener('keydown', onKeyDown)
    }
  }, [el, leaveText])
}
