/* The profile top bar's facts about its machine — where its internet comes out
   («US», `TopBarExitFact`), the memory it takes («2.8 GB»,
   `TopBarMemoryFact`) and the forwarded ports (`WorkspacePortsChip`) — each a
   plain item (no outline, a background only on hover) that opens a small
   popover under it: a title, its facts, and a button to the profile settings'
   section about it. This file holds their shared shell: a popover opens with
   the focus on itself (not on a button whose hint would open on focus and
   take the first Esc), one Esc closes it, it is named for a screen reader by
   its title, and its item's hint stays away while it is open. */
import { useRef, useState, type ReactNode } from 'react'

import { Button } from '~/shared/ui/button'
import { Hint } from '~/shared/ui/hint'
import { Popover, PopoverPopup, PopoverTrigger } from '~/shared/ui/popover'

export type PopoverFoot = { icon: ReactNode; label: string; onOpen: () => void }

/** A popover's title row: its icon, its name and, quieter at the right, a note. */
export function PopoverHead({ icon, title, note }: { icon: ReactNode; title: string; note?: ReactNode }) {
  return (
    <div className="flex items-center gap-1.5 border-b border-border/60 px-3 py-2 text-xs font-medium text-foreground [&_svg]:size-3.5 [&_svg]:text-muted-foreground">
      {icon}
      <span className="min-w-0 flex-1 truncate">{title}</span>
      {note ? <span className="shrink-0 font-normal text-muted-foreground">{note}</span> : null}
    </div>
  )
}

/** A popover's foot: the button to the settings section it is about. */
export function OpenSettingsFoot({ icon, label, onOpen }: PopoverFoot) {
  return (
    <div data-topbar-popover-foot className="border-t border-border/60 p-2">
      <Button size="xs" variant="outline" className="w-full" onClick={onOpen}>
        {icon}
        {label}
      </Button>
    </div>
  )
}

/** Facts as label — value rows. */
export function FactList({ children }: { children: ReactNode }) {
  return <dl className="grid grid-cols-[auto_minmax(0,1fr)] items-baseline gap-x-4 gap-y-1.5 px-3 py-2.5 text-xs">{children}</dl>
}

export function Fact({ label, children }: { label: string; children: ReactNode }) {
  return (
    <>
      <dt className="text-muted-foreground">{label}</dt>
      <dd className="flex min-w-0 items-center gap-1.5 text-foreground">{children}</dd>
    </>
  )
}

/** The item in the top bar and its popover; `children` mount only while it is
 *  open, so what they read is read when the person looks. */
export function FactPopover({ fact, hint, label, name, title, className, width, head, foot, children }: {
  fact: 'exit' | 'ram'
  hint: string
  label: ReactNode
  /** The item's accessible name: what it is, with the words it shows. */
  name: string
  /** The popover's name for a screen reader (its head's title). */
  title: string
  className: string
  width: 'md' | 'lg'
  head: ReactNode
  foot?: PopoverFoot
  children: ReactNode
}) {
  const [open, setOpen] = useState(false)
  const body = useRef<HTMLDivElement>(null)
  const data = fact === 'exit' ? { 'data-profile-exit': '' } : { 'data-profile-ram': '' }
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <Hint side="bottom" text={open ? '' : hint}>
        <PopoverTrigger render={<Button size="xs" variant="ghost-muted" aria-label={name} className={className} {...data} />}>
          {label}
        </PopoverTrigger>
      </Hint>
      <PopoverPopup side="bottom" align="start" width={width} padding="none" aria-label={title} initialFocus={body}>
        <div ref={body} tabIndex={-1} data-topbar-popover={fact} className="flex flex-col outline-none">
          {head}
          {children}
          {foot ? <OpenSettingsFoot {...foot} onOpen={() => { setOpen(false); foot.onOpen() }} /> : null}
        </div>
      </PopoverPopup>
    </Popover>
  )
}
