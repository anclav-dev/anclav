/* A column's heading that sorts a list by it (the processes of a machine):
   its name, and while it sorts, an arrow that says which way. A click on
   it again turns the order around. Numbers' headings sit at the right, as
   their numbers do. */
import { ArrowDownIcon, ArrowUpIcon } from 'lucide-react'

import { cn } from '~/shared/lib/cn'
import { withHint } from './hint'

export type SortDirection = 'asc' | 'desc'

export function SortHead({ label, hint, active, direction, align = 'start', onSort }: {
  label: string
  /** What the column's numbers mean (a hover hint on its heading). */
  hint?: string
  /** This column sorts the list now. */
  active: boolean
  direction: SortDirection
  align?: 'start' | 'end'
  onSort: () => void
}) {
  const Arrow = direction === 'asc' ? ArrowUpIcon : ArrowDownIcon
  return (
    <div role="columnheader" aria-sort={active ? (direction === 'asc' ? 'ascending' : 'descending') : 'none'}
      className={cn('flex min-w-0', align === 'end' && 'justify-end')}>
      {withHint(<button type="button" onClick={onSort}
        className={cn('-mx-1 flex h-6 min-w-0 cursor-pointer items-center gap-1 rounded-sm px-1 text-xs transition-colors duration-hover',
          'focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none',
          align === 'end' && 'flex-row-reverse',
          active ? 'font-medium text-foreground' : 'text-muted-foreground any-hover:hover:text-foreground')}>
        <span className="truncate">{label}</span>
        <Arrow aria-hidden className={cn('size-3 shrink-0 transition-opacity duration-hover', active ? 'opacity-100' : 'opacity-0')} />
      </button>, hint)}
    </div>
  )
}
