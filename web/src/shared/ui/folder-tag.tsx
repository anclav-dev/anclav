/* Shared folder primitives (docs/DESIGN.md §1, §5, §6):
   - `FolderTag`: quiet categorical pill (`bg-tag-N/16 text-tag-N-foreground`,
     `rounded-sm`, `text-3xs`) shown beside a profile's name in Overview (`All`)
     and the ⌘K quick switcher.
   - `FolderColorPicker`: 8-swatch radiogroup with roving tabindex and arrow-key
     navigation for choosing a folder's `--tag-1..8` colour in `FolderDialog`. */
import { useRef } from 'react'
import { CheckIcon } from 'lucide-react'

import type { FolderColor } from '~/shared/api'
import { FOLDER_COLORS, FOLDER_SWATCH_CLASS, FOLDER_TEXT_CLASS } from '~/shared/folders-store'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { VisibleText } from '~/shared/ui/visible-text'

export function FolderTag({ name, color, className }: {
  name: string
  color: FolderColor
  className?: string
}) {
  return (
    <span
      className={cn(
        'relative isolate inline-flex h-4 max-w-28 shrink-0 items-center overflow-hidden rounded-sm px-1.5 text-3xs leading-none font-medium',
        FOLDER_TEXT_CLASS[color],
        className,
      )}
    >
      <span aria-hidden className={cn('pointer-events-none absolute inset-0 -z-1 opacity-16', FOLDER_SWATCH_CLASS[color])} />
      <span className="truncate"><VisibleText text={name} /></span>
    </span>
  )
}

export function FolderSwatch({ color, className }: { color: FolderColor; className?: string }) {
  return <span aria-hidden className={cn('inline-block size-2 shrink-0 rounded-xs', FOLDER_SWATCH_CLASS[color], className)} />
}

export function FolderColorPicker({ value, onChange, label }: {
  value: FolderColor
  onChange: (next: FolderColor) => void
  label: string
}) {
  const buttons = useRef<(HTMLButtonElement | null)[]>([])

  const moveTo = (index: number) => {
    const wrapped = (index + FOLDER_COLORS.length) % FOLDER_COLORS.length
    onChange(FOLDER_COLORS[wrapped])
    buttons.current[wrapped]?.focus()
  }

  return (
    <div role="radiogroup" aria-label={label} className="flex items-center gap-1.5">
      {FOLDER_COLORS.map((color, index) => {
        const chosen = value === color
        return (
          <button
            key={color}
            ref={el => { buttons.current[index] = el }}
            type="button"
            role="radio"
            aria-checked={chosen}
            tabIndex={chosen ? 0 : -1}
            aria-label={t('Colour {n}', { n: String(color) })}
            onClick={() => onChange(color)}
            onKeyDown={e => {
              if (e.key === 'ArrowRight' || e.key === 'ArrowDown') {
                e.preventDefault()
                moveTo(index + 1)
              } else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') {
                e.preventDefault()
                moveTo(index - 1)
              } else if (e.key === 'Home') {
                e.preventDefault()
                moveTo(0)
              } else if (e.key === 'End') {
                e.preventDefault()
                moveTo(FOLDER_COLORS.length - 1)
              }
            }}
            className={cn(
              'flex size-6 cursor-pointer items-center justify-center rounded-sm border transition-[transform,border-color] duration-press ease-out active:scale-[0.98] motion-reduce:transition-none',
              'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring focus-visible:ring-offset-1 focus-visible:ring-offset-background',
              chosen ? 'border-foreground' : 'border-transparent any-hover:hover:border-input',
            )}
          >
            <span className={cn('flex size-4 items-center justify-center rounded-xs', FOLDER_SWATCH_CLASS[color])}>
              {chosen ? <CheckIcon aria-hidden className="size-3 text-background" /> : null}
            </span>
          </button>
        )
      })}
    </div>
  )
}
