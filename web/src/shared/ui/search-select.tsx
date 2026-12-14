/* A choice from a long list, typed to narrow it (a time zone, a language):
   Base UI's combobox in the look of `Select` and `Input` — the field shows the
   value chosen, typing filters the list (anywhere in an item, any case), and
   only an item of the list is ever chosen. Only the rows in view are drawn
   (`lib/visible-rows`): the list holds hundreds; arrow keys bring the row they
   reach into view, and the list opens with the value chosen first (marked),
   the others in order after it. */
import { Combobox } from '@base-ui/react/combobox'
import { CheckIcon, ChevronDownIcon } from 'lucide-react'
import { useLayoutEffect, useMemo, useRef, useState } from 'react'

import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { revealTop, useVisibleRows } from '~/shared/lib/visible-rows'

/** A row's height before one was measured (`h-7`, the desktop's). */
const ROW_PX = 28

export function SearchSelect({ value, options, onChange, label, empty, mono = false, className }: {
  value: string
  options: readonly string[]
  onChange: (value: string) => void
  /** The list's name for a screen reader: there is no label above it. */
  label: string
  /** Said when typing leaves nothing of the list. */
  empty: string
  /** Use monospace font for code/ID lists; defaults to Geist Sans. */
  mono?: boolean
  className?: string
}) {
  const [list, setList] = useState<HTMLDivElement | null>(null)
  const [rowPx, setRowPx] = useState(ROW_PX)
  const ordered = useMemo(() => chosenFirst(options, value), [options, value])
  const reveal = (index: number) => {
    const el = list
    el?.scrollTo({ top: revealTop(index, el.scrollTop, el.clientHeight, rowPx) })
  }
  return (
    <Combobox.Root items={ordered} value={value} autoHighlight virtualized
      onItemHighlighted={(_, d) => { if (d.reason === 'keyboard') reveal(d.index) }}
      onValueChange={next => { if (next !== null && next !== value) onChange(next) }}>
      <Combobox.InputGroup data-slot="search-select" className={cn(
        'relative flex h-8 items-center rounded-md border border-input bg-field text-foreground transition-[border-color] duration-hover ease-out sm:h-7',
        'any-hover:border-foreground/32 focus-within:border-foreground/50 focus-within:ring-1 focus-within:ring-inset focus-within:ring-ring',
        className,
      )}>
        <Combobox.Input aria-label={label}
          className={cn(
            'h-full w-full min-w-0 rounded-[inherit] bg-transparent ps-[calc(--spacing(2)-1px)] pe-7 text-base outline-none placeholder:text-placeholder sm:text-sm',
            mono && 'font-mono',
          )} />
        <Combobox.Trigger aria-label={t('Show the list')}
          className="absolute end-0 flex h-full w-7 cursor-pointer items-center justify-center text-muted-foreground">
          <ChevronDownIcon aria-hidden className="size-3.5 opacity-70" />
        </Combobox.Trigger>
      </Combobox.InputGroup>
      <Combobox.Portal>
        <Combobox.Positioner className="z-popup select-none" sideOffset={4} align="start">
          <Combobox.Popup data-slot="combobox-popup" className="popup-surface min-w-(--anchor-width) origin-(--transform-origin) rounded-md text-foreground shadow-popup outline-none">
            <Combobox.Empty className="px-2 py-1.5 text-muted-foreground text-xs empty:hidden">{empty}</Combobox.Empty>
            <Combobox.List ref={setList} className="max-h-(--available-height) overflow-y-auto overscroll-contain p-0.5 data-empty:p-0">
              <Rows scroller={list} value={value} rowPx={rowPx} onRowPx={setRowPx} mono={mono} />
            </Combobox.List>
          </Combobox.Popup>
        </Combobox.Positioner>
      </Combobox.Portal>
    </Combobox.Root>
  )
}

const byName = new Intl.Collator('en').compare

/** The value chosen first, then the others by name (a zone's region groups
 *  them). */
function chosenFirst(options: readonly string[], value: string): string[] {
  const rest = options.filter(o => o !== value).sort(byName)
  return options.includes(value) ? [value, ...rest] : rest
}

/** The rows in view of the filtered list, each where it stands in the whole. */
function Rows({ scroller, value, rowPx, onRowPx, mono }: {
  scroller: HTMLDivElement | null
  value: string
  rowPx: number
  onRowPx: (px: number) => void
  mono: boolean
}) {
  const items = Combobox.useFilteredItems<string>()
  const { first, last } = useVisibleRows(scroller, items.length, rowPx)
  // The list these rows were last placed for: none before it opened.
  const placed = useRef<readonly string[] | null>(null)
  useLayoutEffect(() => {
    const el = scroller
    if (!el) return
    const drawn = el.querySelector<HTMLElement>('[role="option"]')?.offsetHeight
    if (drawn && drawn !== rowPx) onRowPx(drawn)
    // Opened, or narrowed by typing: from the top, where the value chosen is.
    if (placed.current === items) return
    placed.current = items
    el.scrollTo({ top: 0 })
  })
  return (
    <div className="relative" style={{ height: items.length * rowPx }}>
      {items.slice(first, last).map((item, i) => (
        <Combobox.Item key={item} value={item} index={first + i} style={{ top: (first + i) * rowPx }}
          className={cn(
            'absolute inset-x-0 flex h-8 cursor-pointer items-center gap-2 truncate rounded-sm px-2 text-base outline-none data-highlighted:bg-accent data-highlighted:text-accent-foreground sm:h-7 sm:text-sm',
            mono && 'font-mono',
          )}>
          <span className="min-w-0 flex-1 truncate">{item}</span>
          {item === value ? <CheckIcon aria-hidden className="size-3.5 shrink-0" /> : null}
        </Combobox.Item>
      ))}
    </div>
  )
}
