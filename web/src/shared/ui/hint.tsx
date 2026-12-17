/* Hover hints (docs/DESIGN.md §15): one short line that says what a control
   does or what a state means, with the keys that do the same at its right
   end — the shared `Tooltip` underneath, so every hint has one delay, one
   fade and one look.

   - `Hint` — around one control: `<Hint text={words} action="terminal.show">`.
     A hint never repeats the visible label word for word; with no `text` it
     renders the control alone, so a hint can be conditional.
   - `withHint` — the same for a component that builds its own element (menu
     rows put theirs to the side, `side="inline-end"`).
   - `FullText` — a text cut with «…» that shows its full value on hover,
     and only when it is cut.

   A `Hint`'s words are also the control's accessible description (a hidden
   node it names with `aria-describedby`, kept apart from the page so no row
   or group gains a child), and a disabled control's box takes
   keyboard focus, which opens the hint: a reason or an error is never only
   for the mouse. */
import {
  cloneElement, isValidElement, useId, useRef, useState, type ReactElement, type ReactNode,
} from 'react'
import { createPortal } from 'react-dom'
import type { Tooltip as TooltipPrimitive } from '@base-ui/react/tooltip'

import { cn } from '~/shared/lib/cn'
import { isMacPlatform, shortcutLabel } from '~/shared/lib/keybindings'
import { boundKeys } from '~/shared/lib/live-keys'
import { Tooltip, TooltipPopup, TooltipTrigger } from './tooltip'
import { VisibleText } from './visible-text'

type Side = TooltipPrimitive.Positioner.Props['side']
type Align = TooltipPrimitive.Positioner.Props['align']

export type HintPlacement = { side?: Side; align?: Align }

/** The person's live keys for an action from `KEY_ACTIONS`; nothing when it
 *  has none. Mounted only while a hint is open. */
export function ActionKeys({ action }: { action: string }) {
  const raw = boundKeys(action)
  return raw ? shortcutLabel(raw, isMacPlatform()) : null
}

function keysOf(shortcut: string | undefined, action: string | undefined): ReactNode {
  if (action) return <ActionKeys action={action} />
  return shortcut ? shortcutLabel(shortcut, isMacPlatform()) : undefined
}

/** `element` with a hint: its own children stay, the hint opens next to it. */
export function withHint(
  element: ReactElement,
  text: ReactNode,
  { side = 'top', align, shortcut, detail, keep = false }: HintPlacement & {
    shortcut?: ReactNode
    /** A second, grey line. */
    detail?: ReactNode
    /** Keep the tooltip around the element while there is no text, so the
     *  element is not remounted when its hint comes and goes. */
    keep?: boolean
  } = {},
): ReactElement {
  if (!text && !keep) return element
  const children = (element.props as { children?: ReactNode }).children
  return (
    <Tooltip disabled={!text}>
      {/* No `children` key when the element has none: a trigger that renders
          another trigger (a menu's) keeps the children of the one it renders. */}
      {children === undefined ? <TooltipTrigger render={element} /> : <TooltipTrigger render={element}>{children}</TooltipTrigger>}
      <TooltipPopup side={side} align={align} shortcut={shortcut} hint={detail}>{text}</TooltipPopup>
    </Tooltip>
  )
}

export function Hint({ text, shortcut, action, side, align, wrap = false, className, children }: HintPlacement & {
  /** What it does or means, in a few plain words (≤ ~80 characters). */
  text: ReactNode
  /** Fixed keys, written as in `keybindings` («mod+shift+s»). */
  shortcut?: string
  /** An action id from `KEY_ACTIONS`: the person's own keys, live. */
  action?: string
  /** Hover a box around the control instead of the control itself: for a
   *  control that can be disabled (a disabled button takes no pointer, and
   *  its hint is why it is disabled) or one that does not pass props on. */
  wrap?: boolean
  /** The box's classes (with `wrap`). */
  className?: string
  children: ReactElement
}) {
  const id = useId()
  if (!isValidElement(children)) return children
  const keys = text ? keysOf(shortcut, action) : undefined
  const described = text ? id : undefined
  const control = described ? describedBy(children, described) : children
  // The tooltip stays when the hint comes and goes (a control's disabled
  // reason, a label only while the sidebar is narrow), so the control is
  // never remounted and keeps its focus.
  const hinted = wrap
    ? withHint(
      <span data-slot="hint-box" className={cn('inline-flex max-w-full rounded-sm outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring', className)}
        tabIndex={described && isDisabled(children) ? 0 : undefined} aria-describedby={described}>
        {control}
      </span>,
      text, { side, align, shortcut: keys, keep: true },
    )
    : withHint(control, text, { side, align, shortcut: keys, keep: true })
  return (
    <>
      {hinted}
      {described ? <HintDescription id={described}>{text}</HintDescription> : null}
    </>
  )
}

const DESCRIPTIONS = 'hint-descriptions'

/** The hidden words a control names with `aria-describedby`: in one hidden
 *  box at the end of the page, never beside the control (a toggle group or a
 *  row styles its first and last child). */
export function HintDescription({ id, children }: { id: string; children: ReactNode }) {
  let box = document.getElementById(DESCRIPTIONS)
  if (!box) {
    box = document.createElement('div')
    box.id = DESCRIPTIONS
    box.hidden = true
    document.body.append(box)
  }
  return createPortal(<span id={id}>{children}</span>, box)
}

function isDisabled(element: ReactElement): boolean {
  return Boolean((element.props as { disabled?: unknown }).disabled)
}

/** `element`, described also by the node `id`. */
function describedBy(element: ReactElement, id: string): ReactElement {
  const own = (element.props as { 'aria-describedby'?: string })['aria-describedby']
  return cloneElement(element as ReactElement<{ 'aria-describedby'?: string }>, {
    'aria-describedby': own ? `${own} ${id}` : id,
  })
}

const isCut = (el: HTMLElement | null) =>
  Boolean(el) && el !== null && (el.scrollWidth > el.clientWidth + 1 || el.scrollHeight > el.clientHeight + 1)

/** A text that may not fit: cut with «…», its full value in a hint when cut.
 *  Text from a machine goes through `VisibleText` in both places. */
export function FullText({ text, className, side = 'top', align = 'start' }: HintPlacement & {
  text: string
  className?: string
}) {
  const ref = useRef<HTMLSpanElement | null>(null)
  const [open, setOpen] = useState(false)
  return (
    <Tooltip open={open} onOpenChange={next => setOpen(next && isCut(ref.current))}>
      <TooltipTrigger render={<span ref={ref} data-slot="full-text" className={cn('min-w-0 truncate', className)} />}>
        <VisibleText text={text} />
      </TooltipTrigger>
      <TooltipPopup side={side} align={align} className="max-w-120"><VisibleText text={text} /></TooltipPopup>
    </Tooltip>
  )
}
