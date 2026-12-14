/* Edge chevron indicator for 2-finger trackpad Back/Forward gestures.
   Clean Geist Dark raised surface (`bg-popover`, 1 px `border-input`, bare SVG
   chevron, zero radial glow or blur). Respects both OS reduced motion and
   in-app `data-motion="reduce"`. */
import { ChevronLeftIcon, ChevronRightIcon } from 'lucide-react'

import { cn } from '~/shared/lib/cn'
import type { SwipeState } from '~/shared/lib/swipe-nav'

const MAX_SHIFT_PX = 14
const READY_SCALE = 1.06

function prefersReducedMotion(): boolean {
  if (typeof document !== 'undefined' && document.documentElement.dataset.motion === 'reduce') return true
  return typeof window !== 'undefined'
    && typeof window.matchMedia === 'function'
    && window.matchMedia('(prefers-reduced-motion: reduce)').matches
}

export function SwipeEdgeIndicator({
  swipe,
  position = 'fixed',
}: {
  swipe: SwipeState
  position?: 'fixed' | 'absolute'
}) {
  if (!swipe.direction || swipe.progress <= 0) return null
  const isBack = swipe.direction === 'back'
  const reduced = prefersReducedMotion()
  const shift = reduced ? 0 : Math.round((1 - swipe.progress) * MAX_SHIFT_PX) * (isBack ? -1 : 1)
  const opacity = Math.min(1, 0.25 + swipe.progress * 0.75)
  const transform = swipe.ready && !reduced
    ? `translate3d(${shift}px, -50%, 0) scale(${READY_SCALE})`
    : `translate3d(${shift}px, -50%, 0)`

  return (
    <div
      aria-hidden="true"
      data-slot="swipe-edge-indicator"
      data-direction={swipe.direction}
      data-ready={swipe.ready ? 'true' : undefined}
      className={cn(
        position,
        'pointer-events-none top-1/2 z-sticky flex size-9 items-center justify-center rounded-lg border transition-[background-color,border-color,color] duration-press ease-out motion-reduce:transition-none',
        isBack ? 'left-3' : 'right-3',
        swipe.ready
          ? 'border-foreground/32 bg-accent text-foreground'
          : 'border-input bg-popover text-muted-foreground',
      )}
      style={{
        opacity,
        transform,
      }}
    >
      {isBack ? <ChevronLeftIcon className="size-4 shrink-0" /> : <ChevronRightIcon className="size-4 shrink-0" />}
    </div>
  )
}
