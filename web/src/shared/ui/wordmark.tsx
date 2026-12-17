/* The official anclav brand logo: Tall Monolith SVG mark + flat lowercase
   «anclav» in Geist SemiBold (-0.04em, #ededed). In collapsed rail mode
   (`markOnly`), renders only the SVG mark. */
import { cn } from '~/shared/lib/cn'
import { withHint } from './hint'
import { t } from '~/shared/i18n'

const DEFAULT_MARK_SIZE = 18
const LARGE_MARK_SIZE = 44

export function Wordmark({
  className,
  markOnly = false,
  large = false,
  size,
}: {
  className?: string
  markOnly?: boolean
  large?: boolean
  size?: number
}) {
  const iconSize = size ?? (large ? LARGE_MARK_SIZE : DEFAULT_MARK_SIZE)
  return (
    <span
      translate="no"
      data-wordmark
      className={cn(
        'inline-flex min-w-0 items-center leading-none text-foreground',
        !markOnly && (large ? 'gap-3' : iconSize <= 16 ? 'gap-1.5' : 'gap-2'),
        className,
      )}
    >
      <svg
        width={iconSize}
        height={iconSize}
        viewBox="0 0 32 32"
        fill="none"
        shapeRendering="geometricPrecision"
        aria-hidden="true"
        className="block shrink-0"
      >
        <path
          d="M4 3H28V29H4ZM10 9V23H22V9Z"
          fill="currentColor"
          fillRule="evenodd"
        />
        <rect x="22" y="13" width="6" height="6" fill="var(--brand-accent)" />
      </svg>
      {!markOnly ? (
        <span
          className={cn(
            'wordmark whitespace-nowrap leading-none',
            large ? 'text-wordmark-lg' : 'text-wordmark',
          )}
        >
          anclav
        </span>
      ) : null}
    </span>
  )
}

/** The wordmark as a button (veil's `HomeWordmark`): it leads home. */
export function WordmarkButton({
  label,
  onClick,
  markOnly = false,
  size,
}: {
  label: string
  onClick: () => void
  markOnly?: boolean
  size?: number
}) {
  return withHint(
    <button
      type="button"
      onClick={onClick}
      aria-label={label}
      className="inline-flex shrink-0 cursor-pointer items-center rounded-md py-1 outline-none transition-opacity duration-hover will-change-transform hover:opacity-80 focus-visible:ring-2 focus-visible:ring-ring"
    >
      <Wordmark markOnly={markOnly} size={size} />
    </button>,
    t('All your profiles and their machines at a glance'), { side: 'bottom' },
  )
}
