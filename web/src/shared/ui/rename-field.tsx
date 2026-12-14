/* `RenameField`: a name edited in place — a conversation in the header or
   the sidebar, a computer in its card (docs/DESIGN.md §1, §8). The text is
   selected on open; Enter keeps the new name, Esc gives up, leaving the
   field keeps or gives up as the caller says (`blur`). Transparent with a
   quiet neutral border and the shared Tab focus ring; 14 px medium text, 20 px
   high in a row (`sm`) or 28 px in a header. */
import { useRef } from 'react'
import { cn } from '~/shared/lib/cn'

export function RenameField({ initial, label, placeholder, size = 'default', blur, onCommit, onCancel, className }: {
  initial: string
  /** The field's accessible name. */
  label: string
  placeholder?: string
  size?: 'sm' | 'default'
  /** What leaving the field does: keep the typed name or give up. */
  blur: 'commit' | 'cancel'
  /** The typed name, trimmed. */
  onCommit: (name: string) => void
  onCancel: () => void
  className?: string
}) {
  // Enter or Esc closes the field; the blur that follows must not act again.
  const done = useRef(false)
  const finish = (act: () => void) => {
    if (done.current) return
    done.current = true
    act()
  }
  return (
    <input autoFocus dir="auto" aria-label={label} placeholder={placeholder} defaultValue={initial}
      className={cn('min-w-0 flex-1 rounded-sm border border-foreground/32 bg-transparent text-sm font-medium text-foreground outline-none',
        'placeholder:text-placeholder focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-ring',
        size === 'sm' ? 'h-5 px-0.5' : 'h-7 px-1', className)}
      onFocus={e => e.currentTarget.select()}
      onBlur={e => {
        const value = e.currentTarget.value.trim()
        finish(() => (blur === 'commit' ? onCommit(value) : onCancel()))
      }}
      onKeyDown={e => {
        if (e.key === 'Escape') { e.preventDefault(); finish(onCancel) }
        if (e.key === 'Enter') {
          e.preventDefault()
          const value = e.currentTarget.value.trim()
          finish(() => onCommit(value))
        }
      }} />
  )
}
