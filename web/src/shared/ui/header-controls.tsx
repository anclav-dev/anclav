/* The controls at the right end of a window's or a panel's header — the one
   place they are drawn (docs/DESIGN.md §17, «Windows and panels»):

   - a separate window (the browser's window, the browser in the work area):
     «–» puts it away and keeps what it shows running, «✕» closes it and what
     it shows, without asking unless something would really be lost;
   - a panel inside the app (profile settings, a drawer, a full view in it):
     «⤢» / «⤡» expands it over the area / collapses it back to the side, «✕»
     closes it; Esc closes the top one (`usePanelEscape`).

   The order is fixed: «–», «⤢»/«⤡», then «✕», always last at the far right. */
import type { ReactNode } from 'react'
import { Maximize2Icon, Minimize2Icon, MinusIcon, XIcon } from 'lucide-react'

import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'

import { IconButton } from './button'

type ExpandControl = {
  expanded: boolean
  onToggle: () => void
  /** Defaults: «Expand» / «Collapse to the side panel». */
  expandLabel?: string
  collapseLabel?: string
  /** What expanding gives, as a hint line; and the keys that do it. */
  hint?: string
  action?: string
}

export type HeaderControlsProps = {
  /** The header's own actions, drawn before the window controls. */
  children?: ReactNode
  /** A window only: «–» puts it away; what it shows keeps running. */
  minimize?: { onMinimize: () => void; label?: string; hint?: string; action?: string }
  /** A panel only: «⤢» / «⤡». */
  expand?: ExpandControl
  /** «✕»: closes the window or the panel. */
  onClose: () => void
  closeLabel?: string
  /** What closing does, when its name does not say it (what keeps running). */
  closeHint?: string
  closeAction?: string
  /** A hairline between the header's own actions and the window controls. */
  divided?: boolean
  /** Hints below the controls, right under each: a window's title bar or a
   *  pane's top bar, where a hint above would leave the window or cover more. */
  hintSide?: 'top' | 'bottom'
  className?: string
}

export function HeaderControls({
  children, minimize, expand, onClose, closeLabel, closeHint, closeAction, divided = false, hintSide = 'top', className,
}: HeaderControlsProps) {
  return (
    <div data-header-controls className={cn('flex shrink-0 items-center gap-1', className)}>
      {children}
      <div
        data-header-window-controls
        className={cn('flex items-center gap-1', divided && children ? 'ms-1.5 border-s border-border/60 ps-2.5' : null)}
      >
        {minimize ? (
          <IconButton data-header-control="minimize" label={minimize.label ?? t('Minimize')} hint={minimize.hint}
            action={minimize.action} hintSide={hintSide} onClick={minimize.onMinimize}>
            <MinusIcon aria-hidden />
          </IconButton>
        ) : null}
        {expand ? <ExpandButton {...expand} hintSide={hintSide} /> : null}
        <IconButton data-header-control="close" label={closeLabel ?? t('Close')} hint={closeHint} action={closeAction}
          hintSide={hintSide} onClick={onClose}>
          <XIcon aria-hidden />
        </IconButton>
      </div>
    </div>
  )
}

function ExpandButton({ expanded, onToggle, expandLabel, collapseLabel, hint, action, hintSide }: ExpandControl & {
  hintSide: 'top' | 'bottom'
}) {
  return (
    <IconButton
      hintSide={hintSide}
      data-header-control={expanded ? 'collapse' : 'expand'}
      label={expanded ? (collapseLabel ?? t('Collapse to the side panel')) : (expandLabel ?? t('Expand'))}
      hint={expanded ? undefined : hint}
      action={action}
      onClick={onToggle}
    >
      {expanded ? <Minimize2Icon aria-hidden /> : <Maximize2Icon aria-hidden />}
    </IconButton>
  )
}
