/* `ClosableTab`: a tab that can be closed, in a row of open things
   (docs/DESIGN.md §1, §8). Two looks:

   - `chip` — the right panel's instances: a rounded chip, the active one on
     `bg-accent` with a border; the cross shows on hover over the end of the
     label (which fades there), so the tabs do not move apart;
   - `editor` — open files, the work area's tabs: flat cells divided by a
     line, the active one on the page background with an accent bar on top
     (none while its row is not the one with the keys, `quiet`).

   Both: the label is the tab (`role="tab"`), the cross is a 20 px icon
   button, the middle mouse button closes, the active tab scrolls itself
   into view, and the whole tab carries the shared focus ring. Data
   attributes go to the tab's box. */
import { XIcon } from 'lucide-react'
import { useEffect, useRef, type ComponentProps, type ReactNode } from 'react'
import { cn } from '~/shared/lib/cn'
import { isMacPlatform, shortcutLabel } from '~/shared/lib/keybindings'
import { withHint } from './hint'

/** ⌘W closes the focused tab (Ctrl+Shift+W off a Mac: `pane.close`). */
const closeKeys = () => shortcutLabel(isMacPlatform() ? 'mod+w' : 'mod+shift+w', isMacPlatform())

export type ClosableTabLook = 'chip' | 'editor'

const BOX: Record<ClosableTabLook, { base: string; active: string; idle: string }> = {
  chip: {
    base: 'h-7 max-w-44 rounded-md border px-2',
    active: 'border-border bg-accent text-foreground',
    idle: 'border-transparent text-muted-foreground any-hover:hover:bg-accent/60 any-hover:hover:text-foreground',
  },
  editor: {
    base: 'max-w-52 gap-1 border-e border-border/60 ps-3 pe-1',
    active: 'bg-background text-foreground',
    idle: 'bg-muted/40 text-muted-foreground any-hover:hover:text-foreground',
  },
}
const LABEL: Record<ClosableTabLook, (active: boolean) => string> = {
  chip: active => active ? 'pe-4' : 'group-hover/tab:mask-[linear-gradient(to_left,transparent_1.25rem,black_2.25rem)]',
  editor: () => 'h-full',
}
const CLOSE: Record<ClosableTabLook, string> = {
  chip: 'absolute end-1 top-1/2 -translate-y-1/2',
  editor: 'shrink-0',
}

const FOCUS = 'has-[[role=tab]:focus-visible]:ring-2 has-[[role=tab]:focus-visible]:ring-inset has-[[role=tab]:focus-visible]:ring-ring'

export function ClosableTab({ look, active, quiet = false, children, title, titleDetail, closeLabel, closeTitle, closeContent, keepClose = false,
  pinned = false, onActivate, onPin, onClose, className, ...box }: Omit<ComponentProps<'div'>, 'title' | 'children'> & {
  look: ClosableTabLook
  active: boolean
  /** `editor`: the active tab of a row without the keys — no accent bar. */
  quiet?: boolean
  /** The label: an icon and the name, as the tab's content. */
  children: ReactNode
  /** A hint on the label (the full name or path). */
  title?: string
  /** A grey second line under it (what a temporary tab is). */
  titleDetail?: string
  /** The accessible name of the cross, and its hint. */
  closeLabel: string
  closeTitle?: string
  /** What the cross shows instead of «×» (an unsaved file's dot). */
  closeContent?: ReactNode
  /** The cross stays visible on an inactive tab (an unsaved file). */
  keepClose?: boolean
  /** Anclav: a tab that stays (the app's home): no cross, no middle click. */
  pinned?: boolean
  onActivate: () => void
  /** A double click: keep a temporary tab. */
  onPin?: () => void
  onClose: () => void
}) {
  const ref = useRef<HTMLDivElement | null>(null)
  useEffect(() => {
    // I move it myself: a new or chosen tab goes into the visible part of the row.
    if (active) ref.current?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  }, [active])
  const shownClose = active || keepClose
  return (
    <div ref={ref} data-slot="closable-tab" {...box}
      onMouseDown={e => { if (e.button === 1) e.preventDefault() }}
      onAuxClick={e => { if (e.button === 1 && !pinned) { e.preventDefault(); onClose() } }}
      className={cn('group/tab relative flex shrink-0 items-center text-xs transition-colors duration-hover', FOCUS,
        BOX[look].base, active ? BOX[look].active : BOX[look].idle, className)}>
      {look === 'editor' && active && !quiet ? <span aria-hidden className="absolute inset-x-0 top-0 h-0.5 bg-foreground/32" /> : null}
      {withHint(<button type="button" role="tab" aria-selected={active} onClick={onActivate} onDoubleClick={onPin}
        className={cn('flex min-w-0 cursor-pointer items-center gap-1.5 outline-none', pinned ? 'h-full' : LABEL[look](active))}>
        {children}
      </button>, title, { side: 'bottom', align: 'start', detail: titleDetail })}
      {pinned ? null : withHint(<button type="button" aria-label={closeLabel} onClick={onClose}
        className={cn('group/close flex size-5 cursor-pointer items-center justify-center rounded-sm text-muted-foreground outline-none',
          'transition-opacity duration-hover any-hover:hover:bg-muted any-hover:hover:text-foreground',
          'focus-visible:opacity-100 focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring',
          CLOSE[look], shownClose ? 'opacity-100' : 'opacity-0 group-hover/tab:opacity-100')}>
        {closeContent ?? <XIcon aria-hidden className="size-3" />}
      </button>, closeTitle ?? closeLabel, { side: 'bottom', shortcut: closeKeys() })}
    </div>
  )
}
