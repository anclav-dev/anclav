/* A list that shows its first few rows and folds the rest (docs/DESIGN.md §9):
   under them a quiet row «N more …» (its words from the caller, with the
   plural) unfolds the rest in place, and «Collapse» folds them back. One
   component for every such list (a profile's projects, its browser's tabs). */
import { useState, type ReactNode } from 'react'
import { ChevronDownIcon } from 'lucide-react'

import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'

import { InlineButton } from './button'
import { Collapsible, CollapsiblePanel } from './collapsible'

/** How many rows show before the rest fold. */
export const MORE_LIST_SHOWN = 5

export function MoreList({ items, more, shown = MORE_LIST_SHOWN }: {
  /** The rows, each keyed. */
  items: ReactNode[]
  /** The fold row's words for `hidden` rows («3 more projects»). */
  more: (hidden: number) => string
  shown?: number
}) {
  const [all, setAll] = useState(false)
  const hidden = items.length - shown
  if (hidden <= 0) return <>{items}</>
  return (
    <>
      {items.slice(0, shown)}
      <Collapsible open={all} onOpenChange={setAll} className="stage-panel-divided last:rounded-b-2xl">
        <CollapsiblePanel>
          <div className="stage-panel-divided">{items.slice(shown)}</div>
        </CollapsiblePanel>
        <div data-more-list-fold className="flex h-9 items-center px-4 last:rounded-b-2xl">
          <InlineButton tone="quiet" aria-expanded={all} onClick={() => setAll(v => !v)}>
            <ChevronDownIcon
              aria-hidden
              className={cn(
                'size-3.5 transition-transform duration-hover ease-out motion-reduce:transition-none',
                all && 'rotate-180',
              )}
            />
            {all ? t('Collapse') : more(hidden)}
          </InlineButton>
        </div>
      </Collapsible>
    </>
  )
}
