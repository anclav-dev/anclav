/* Floating keycap badge revealed while Meta is held (`shared/lib/shortcut-hints.ts`,
   styles in `styles/design-tokens.css`). Driven purely by `:root[data-shortcut-hints="on"]`
   so holding and releasing Meta triggers zero React re-renders. Always reads live
   customizable keybindings when given an `action` id, and stays `aria-hidden` so
   screen readers do not repeat hotkeys. */
import { cva, type VariantProps } from 'class-variance-authority'

import { cn } from '~/shared/lib/cn'
import { isMacPlatform, shortcutLabel } from '~/shared/lib/keybindings'
import { useKeybindings } from '~/shared/lib/use-keybindings'

const shortcutHintVariants = cva(
  'pointer-events-none select-none whitespace-nowrap inline-flex h-5 min-w-5 items-center justify-center rounded-xs border border-foreground/32 bg-popup px-1.5 font-mono text-3xs leading-none font-medium text-foreground shadow-popup motion-reduce:transition-none',
  {
    defaultVariants: {
      placement: 'overlay-right',
    },
    variants: {
      placement: {
        inline: 'shrink-0',
        'overlay-right': 'absolute top-1/2 end-1.5 z-sticky -translate-y-1/2',
        'overlay-left': 'absolute top-1/2 end-full z-sticky me-1.5 -translate-y-1/2',
        'overlay-bottom': 'absolute top-full start-1/2 z-sticky mt-1 -translate-x-1/2 rtl:translate-x-1/2',
        'overlay-bottom-start': 'absolute top-full start-0 z-sticky mt-1',
        'overlay-bottom-end': 'absolute top-full end-0 z-sticky mt-1',
        'overlay-top': 'absolute bottom-full start-1/2 z-sticky mb-1 -translate-x-1/2 rtl:translate-x-1/2',
        'overlay-top-right': 'absolute -top-2 -end-1.5 z-sticky',
        'overlay-center': 'absolute top-1/2 start-1/2 z-sticky -translate-x-1/2 rtl:translate-x-1/2 -translate-y-1/2',
      },
    },
  },
)

export type ShortcutHintPlacement = NonNullable<VariantProps<typeof shortcutHintVariants>['placement']>

export type ShortcutHintProps = {
  /** Action id from `KEY_ACTIONS`; tracks live user rebindings via `useKeybindings`. */
  action?: string
  /** Fixed or explicit shortcut string (e.g. `'mod+1'`), formatted for the current platform. */
  shortcut?: string
  /** Pre-formatted label override; renders nothing when empty. */
  keys?: string
  /** Placement relative to the parent control (which must be `relative` for overlays). */
  placement?: ShortcutHintPlacement
  className?: string
}

export function ShortcutHint({ action, shortcut, keys, placement = 'overlay-right', className }: ShortcutHintProps) {
  if (action) {
    return <ActionHint action={action} placement={placement} className={className} />
  }
  const label = keys !== undefined ? keys : shortcut ? shortcutLabel(shortcut, isMacPlatform()) : ''
  return <HintBadge label={label} placement={placement} className={className} />
}

function ActionHint({ action, placement, className }: {
  action: string
  placement: ShortcutHintPlacement
  className?: string
}) {
  const { bindings } = useKeybindings()
  const raw = bindings[action]
  const label = raw ? shortcutLabel(raw, isMacPlatform()) : ''
  return <HintBadge label={label} placement={placement} className={className} />
}

function HintBadge({ label, placement, className }: {
  label: string
  placement: ShortcutHintPlacement
  className?: string
}) {
  if (!label) return null
  return (
    <kbd
      aria-hidden="true"
      data-slot="shortcut-hint"
      data-placement={placement}
      className={cn(shortcutHintVariants({ placement }), className)}
    >
      {label}
    </kbd>
  )
}
