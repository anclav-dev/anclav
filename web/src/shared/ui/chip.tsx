/* `Chip`: a small bordered tag for something attached to a message — a file,
   a folder, a comment on a line (docs/DESIGN.md §1, §8). An icon, the name
   (a button when the chip opens what it names), an optional quiet note and
   a 16 px cross that removes it. 12 px text on a muted fill; the name and
   the cross carry the shared focus ring. Data attributes go to the box. */
import { XIcon } from 'lucide-react'
import type { ComponentProps, ReactNode } from 'react'
import { cn } from '~/shared/lib/cn'
import { withHint } from './hint'

const FOCUS = 'outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring'

export function Chip({ icon, children, nameTitle, mono = false, disabled = false, onOpen, note, removeLabel, onRemove, className, ...box }:
  Omit<ComponentProps<'span'>, 'children'> & {
  icon?: ReactNode
  /** The name. */
  children: ReactNode
  /** A hint on the name (a whole path, the comment's text). */
  nameTitle?: string
  mono?: boolean
  disabled?: boolean
  /** Opens what the chip names; without it the name is plain text. */
  onOpen?: () => void
  /** A quiet word after the name («read only»). */
  note?: ReactNode
  removeLabel: string
  onRemove: () => void
}) {
  const name = cn('min-w-0 truncate py-0.5 text-start text-foreground', mono && 'font-mono')
  return (
    <span data-slot="chip" {...box}
      className={cn('inline-flex max-w-full items-center gap-1 rounded-sm border border-input bg-secondary ps-1.5 text-xs', className)}>
      {icon ? <span className="flex shrink-0 [&_svg]:size-3">{icon}</span> : null}
      {onOpen ? (
        withHint(<button type="button" onClick={onOpen}
          className={cn(name, FOCUS, 'cursor-pointer rounded-sm any-hover:hover:text-foreground')}>{children}</button>, nameTitle)
      ) : withHint(<span className={name}>{children}</span>, nameTitle)}
      {note ? <span className="shrink-0 text-muted-foreground">{note}</span> : null}
      {withHint(<button type="button" disabled={disabled} aria-label={removeLabel} onClick={onRemove}
        className={cn(FOCUS, 'me-0.5 flex size-4 shrink-0 cursor-pointer items-center justify-center rounded-sm text-muted-foreground',
          'transition-colors duration-press any-hover:hover:bg-accent any-hover:hover:text-foreground',
          'disabled:pointer-events-none disabled:opacity-50')}>
        <XIcon aria-hidden className="size-3" />
      </button>, removeLabel)}
    </span>
  )
}
