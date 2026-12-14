/* `ListRow`: a row of a list that picks or opens something (docs/DESIGN.md
   §1–2): 28 (dense), 32 (navigation), 36 (pickers) or 44 px (touch — the
   phone's finger-sized rows) high, a leading
   icon, the label with its quiet note (or a second line under it), and
   whatever stands at the end. Hover `bg-accent/60`, selected `bg-accent`,
   the shared focus ring, disabled at 64 %. One meaning, one component:
   every picker row is `ListRow` (an option of a list box), every row that
   opens or folds something is `ListRowButton` (a button). Dense rows sit in
   panels and carry 12 px text; the others 14 px. A `flush` row spans a
   card or a bordered list edge to edge: square, inset like the card's own
   text (16 px). */
import type { ComponentProps, MouseEvent, ReactNode } from 'react'
import { cn } from '~/shared/lib/cn'

export type ListRowSize = 'dense' | 'nav' | 'picker' | 'touch'

const SIZE: Record<ListRowSize, string> = {
  dense: 'min-h-7 gap-1.5 rounded-md px-1.5 text-xs',
  nav: 'min-h-7 gap-2 rounded-md px-2 text-sm',
  picker: 'min-h-8 gap-2 rounded-md px-2 text-sm',
  touch: 'min-h-11 gap-3 rounded-md px-3 text-sm',
}
/** A row with a second line grows with it and keeps air above and below. */
const TWO_LINES: Record<ListRowSize, string> = { dense: 'py-1', nav: 'py-1.5', picker: 'py-1.5', touch: 'py-2' }
const DESCRIPTION: Record<ListRowSize, string> = { dense: 'text-2xs', nav: 'text-xs', picker: 'text-xs', touch: 'text-xs' }

const FOCUS = 'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring focus-visible:ring-offset-1 focus-visible:ring-offset-background'

type Look = {
  size?: ListRowSize
  /** Edge to edge in a card or a bordered list. */
  flush?: boolean
  selected?: boolean
  disabled?: boolean
  leading?: ReactNode
  label: ReactNode
  /** A quiet note right after the label (an account, a reason). */
  note?: ReactNode
  /** A second, quiet line under the label (a path, a summary). */
  description?: ReactNode
  /** What stands at the end: a value, a check, a count. */
  trailing?: ReactNode
  className?: string
}

/** A row's hover and selection, for rows of a surface with its own markup
 *  (a tree, a file list) that must look like every other list. */
export function rowState(selected: boolean): string {
  return cn('transition-colors duration-press ease-out',
    selected ? 'bg-accent' : 'any-hover:hover:bg-accent/60 data-popup-open:bg-accent/60')
}

function rowClass({ size = 'picker', flush = false, selected = false, disabled = false, description, className = '' }: Look): string {
  return cn(
    'flex w-full min-w-0 cursor-pointer items-center text-left',
    FOCUS, SIZE[size], description && TWO_LINES[size], flush && 'rounded-none px-4',
    rowState(selected),
    disabled && 'cursor-not-allowed opacity-64 any-hover:hover:bg-transparent',
    className,
  )
}

function RowContent({ size = 'picker', leading, label, note, description, trailing }: Look) {
  return (
    <>
      {leading ? <span className="flex shrink-0 items-center self-center">{leading}</span> : null}
      {description ? (
        <span className="flex min-w-0 flex-1 flex-col items-start gap-0.5">
          <span className="flex max-w-full min-w-0 items-baseline gap-2">
            <span className="min-w-0 truncate">{label}</span>
            {note ? <span className="min-w-0 truncate text-xs text-muted-foreground">{note}</span> : null}
          </span>
          <span className={`max-w-full truncate text-muted-foreground ${DESCRIPTION[size]}`}>{description}</span>
        </span>
      ) : (
        /* The label keeps its room; a long note (a reason) is what gets cut. */
        <span className="flex min-w-0 flex-1 items-baseline gap-2">
          <span className="max-w-full shrink-0 truncate">{label}</span>
          {note ? <span className="min-w-0 truncate text-xs text-muted-foreground">{note}</span> : null}
        </span>
      )}
      {trailing ? <span className="flex shrink-0 items-center gap-1.5">{trailing}</span> : null}
    </>
  )
}

/** A picker row: an option of a list box, chosen by click, Enter or Space. */
export function ListRow({ onSelect, ...props }: Look & { onSelect?: () => void; 'aria-label'?: string }) {
  const { disabled = false, selected = false, size = 'picker' } = props
  return (
    <div role="option" aria-selected={selected} aria-disabled={disabled || undefined} tabIndex={disabled ? -1 : 0}
      data-list-row={size} className={rowClass(props)} aria-label={props['aria-label']}
      onClick={() => { if (!disabled) onSelect?.() }}
      onKeyDown={e => {
        if (disabled || (e.key !== 'Enter' && e.key !== ' ')) return
        e.preventDefault()
        onSelect?.()
      }}>
      <RowContent {...props} />
    </div>
  )
}

/** A row that opens, folds or does something: a button with the row's look.
 *  `children` take the place of the label and its lines when a row shows
 *  more than a name (a node of a tree with its facts). */
export function ListRowButton({ size = 'picker', flush, selected, disabled, leading, label, note, description, trailing, className,
  children, ...button }: Omit<Look, 'label'> & { label?: ReactNode }
  & Omit<ComponentProps<'button'>, keyof Look | 'type'>) {
  const look = { size, flush, selected, disabled, leading, label, note, description, trailing, className }
  return (
    <button type="button" data-list-row={size} disabled={disabled}
      className={rowClass({ ...look, description: children === undefined ? description : true })} {...button}>
      {children === undefined ? <RowContent {...look} /> : (
        <>
          {leading ? <span className="flex shrink-0 items-center self-center">{leading}</span> : null}
          {children}
          {trailing ? <span className="flex shrink-0 items-center gap-1.5">{trailing}</span> : null}
        </>
      )}
    </button>
  )
}

/** A row that opens its thing and holds small controls of its own (an address
 *  shown on a click, the action a note under it offers): a button may not
 *  hold buttons, so the opening button lies under the content and covers the
 *  row, and the controls stand above it. The row's hover and focus ring; the
 *  content stacks (the row's line, notes under it). */
export function OpenRow({ label, rounded = false, selected = false, size = 'default', onOpen, children }: {
  label: string
  /** Round the row and its focus ring (e.g. inset popover lists like the tray). */
  rounded?: boolean
  /** Highlight row as part of an active multi-selection. */
  selected?: boolean
  /** `dense`: compact tray / popover rows (28 px, tight padding) instead of 44 px list rows. */
  size?: 'default' | 'dense'
  onOpen: (event: MouseEvent<HTMLButtonElement>) => void
  children: ReactNode
}) {
  return (
    <div
      data-list-row="open"
      data-selected={selected ? '' : undefined}
      className={cn(
        'relative isolate flex min-w-0 flex-col',
        rounded && 'rounded-sm',
        rowState(selected),
      )}
    >
      <button type="button" aria-label={label} aria-pressed={selected || undefined} onClick={onOpen} className={cn('absolute inset-0 z-0 cursor-pointer rounded-[inherit]', FOCUS)} />
      <div className={cn(
        'pointer-events-none relative z-1 flex min-w-0 flex-col justify-center gap-1 [&_button]:pointer-events-auto',
        size === 'dense' ? 'min-h-7 px-2 py-1 text-xs' : 'min-h-11 px-4 py-2 text-sm',
      )}>
        {children}
      </div>
    </div>
  )
}
