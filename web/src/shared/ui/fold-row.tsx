/* `FoldRow`: one thing of a list in a card (docs/DESIGN.md §13) — a `SettingsRow`
   that folds its details open: its 16 px icon with the status as a dot on the
   corner, the name, one quiet summary, and at the right end the one action the
   thing needs now (`actions`) and the chevron. The whole row folds; a click on
   an action does not. The details are `SettingsRow`s in a `SettingsGroup`
   `variant="fold"`, facts or a sub-list. */
import type { ReactNode } from 'react'
import { ChevronDownIcon } from 'lucide-react'

import { cn } from '~/shared/lib/cn'
import { Button } from '~/shared/ui/button'
import { Collapsible, CollapsiblePanel } from '~/shared/ui/collapsible'
import { Dot, type DotTone } from '~/shared/ui/dot'
import { SettingsRow } from '~/shared/ui/settings/settings-layout'

export function FoldRow({ icon, tone, toneHint, title, badge, summary, meta, actions, open, onOpenChange, label, flushTop = false, flushBottom = false, children }: {
  /** 16 px, plain colour (a provider's mark keeps its own). */
  icon: ReactNode
  tone: DotTone
  /** What the dot's colour means here (its hover hint). */
  toneHint?: string
  title: ReactNode
  /** Optional quiet badge next to the title (e.g. an installed version). */
  badge?: ReactNode
  summary: ReactNode
  /** Optional non-interactive status pill before the action button; clicking it folds the row. */
  meta?: ReactNode
  actions?: ReactNode
  open: boolean
  onOpenChange: (open: boolean) => void
  /** The chevron button's name for a screen reader, when the title is not enough or not a string. */
  label?: string
  /** Omit top corner rounding when rows sit below another bar inside the card. */
  flushTop?: boolean
  /** Omit bottom corner rounding when rows sit above a footer/pagination bar. */
  flushBottom?: boolean
  children: ReactNode
}) {
  const ariaLabel = label ?? (typeof title === 'string' ? title : undefined)
  return (
    <Collapsible
      open={open}
      onOpenChange={onOpenChange}
      className={cn('overflow-clip', !flushTop && 'first:rounded-t-2xl', !flushBottom && 'last:rounded-b-2xl')}
    >
      <SettingsRow
        title={title}
        inheritance={badge}
        icon={
          <span className="relative flex">
            {icon}
            <Dot tone={tone} hint={toneHint} className="absolute -right-0.5 -bottom-0.5 ring-2 ring-card" />
          </span>
        }
        description={summary}
        className="group/row cursor-pointer rounded-none transition-colors duration-press ease-out any-hover:hover:bg-accent/60"
        onClick={() => onOpenChange(!open)}
        control={
          <>
            {meta}
            {actions ? (
              <span className="contents" onClick={event => event.stopPropagation()}>{actions}</span>
            ) : null}
            <Button size="icon-xs" variant="ghost-muted" aria-expanded={open} aria-label={ariaLabel}>
              <ChevronDownIcon aria-hidden className={cn(
                'text-muted-foreground transition-transform duration-hover ease-out motion-reduce:transition-none',
                open && 'rotate-180',
              )} />
            </Button>
          </>
        } />
      <CollapsiblePanel>{children}</CollapsiblePanel>
    </Collapsible>
  )
}
