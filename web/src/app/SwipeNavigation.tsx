/* Main-window 2-finger horizontal trackpad Back/Forward navigation.
   Listens once for pixel-mode horizontal `wheel` gestures with a strict
   scroll/surface/modal guard, subscribes to native macOS `NSEvent.phase`
   transitions (`swipe-phase`) for 0 ms finger-lift commits with zero inertia
   leakage, renders a subtle edge chevron indicator, and preserves a single
   tracker instance across navigation state changes. */
import { useEffect, useEffectEvent, useRef, useState } from 'react'

import { api } from '~/shared/api'
import {
  APP_SWIPE_CONFIG, hasBlockedSwipeContext, hasHorizontalScrollableAncestor,
  NATIVE_PENDING_END_MS, type NativeSwipePhase, SwipeGestureTracker, type SwipeState,
} from '~/shared/lib/swipe-nav'
import { SwipeEdgeIndicator } from '~/shared/ui/swipe-edge-indicator'

const IDLE: SwipeState = { direction: null, progress: 0, ready: false }
const PROGRESS_RENDER_EPSILON = 0.02

export type SwipePhaseSubscriber = (listener: (phase: NativeSwipePhase) => void) => () => void

const IGNORED_WHEEL = (e: WheelEvent) =>
  e.ctrlKey || e.metaKey || e.altKey || e.shiftKey || e.deltaMode !== 0

const mergeSwipe = (prev: SwipeState, next: SwipeState): SwipeState => (
  prev.direction === next.direction
  && Math.abs(prev.progress - next.progress) < PROGRESS_RENDER_EPSILON
  && prev.ready === next.ready
    ? prev
    : next
)

export function SwipeNavigation({
  canBack,
  canForward,
  onBack,
  onForward,
  subscribePhase = api.onSwipePhase,
}: {
  canBack: boolean
  canForward: boolean
  onBack: () => void
  onForward: () => void
  subscribePhase?: SwipePhaseSubscriber
}) {
  const [swipe, setSwipe] = useState<SwipeState>(IDLE)
  const trackerRef = useRef<SwipeGestureTracker | null>(null)
  const releaseTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null)

  const readNavFlags = useEffectEvent(() => ({ canBack, canForward }))
  const handleTrigger = useEffectEvent((dir: 'back' | 'forward') => {
    if (dir === 'back') onBack()
    else onForward()
  })

  useEffect(() => {
    const tracker = trackerRef.current ?? new SwipeGestureTracker(APP_SWIPE_CONFIG)
    trackerRef.current = tracker
    const clearRelease = () => {
      if (releaseTimerRef.current !== null) {
        clearTimeout(releaseTimerRef.current)
        releaseTimerRef.current = null
      }
    }
    const applyStep = (step: { triggered: 'back' | 'forward' | null; state: SwipeState }) => {
      if (step.triggered) {
        setSwipe(IDLE)
        handleTrigger(step.triggered)
      } else {
        setSwipe(prev => mergeSwipe(prev, step.state))
      }
    }
    const scheduleRelease = (ready: boolean) => {
      clearRelease()
      const delay = ready ? APP_SWIPE_CONFIG.releaseMs : APP_SWIPE_CONFIG.idleResetMs
      releaseTimerRef.current = setTimeout(() => {
        releaseTimerRef.current = null
        if (hasBlockedSwipeContext(null)) {
          setSwipe(tracker.reset())
          return
        }
        applyStep(tracker.finish(performance.now(), readNavFlags()))
      }, delay)
    }
    const schedulePendingEnd = () => {
      clearRelease()
      releaseTimerRef.current = setTimeout(() => {
        releaseTimerRef.current = null
        setSwipe(tracker.cancelPendingEnd())
      }, NATIVE_PENDING_END_MS)
    }
    const onNativePhase = (phase: NativeSwipePhase) => {
      clearRelease()
      const safePhase: NativeSwipePhase = hasBlockedSwipeContext(null) && phase === 'ended' ? 'cancelled' : phase
      applyStep(tracker.onNativePhase(safePhase, performance.now(), readNavFlags()))
      if (tracker.isPendingEnd()) schedulePendingEnd()
    }
    const onWheel = (event: WheelEvent) => {
      if (IGNORED_WHEEL(event)) return
      const now = performance.now()
      if (hasBlockedSwipeContext(event.target)) {
        clearRelease()
        setSwipe(tracker.reset())
        return
      }
      if (hasHorizontalScrollableAncestor(event.target, event.deltaX)) {
        clearRelease()
        setSwipe(tracker.latch(now))
        return
      }
      const step = tracker.feed({ deltaX: event.deltaX, deltaY: event.deltaY, now, ...readNavFlags() })
      applyStep(step)
      if (!step.triggered && !tracker.isNativeActive() && step.state.direction) scheduleRelease(step.state.ready)
      else clearRelease()
    }
    const onBlur = () => {
      clearRelease()
      setSwipe(tracker.reset())
    }

    const unlistenPhase = subscribePhase(onNativePhase)
    window.addEventListener('wheel', onWheel, { passive: true })
    window.addEventListener('blur', onBlur)
    return () => {
      clearRelease()
      unlistenPhase()
      window.removeEventListener('wheel', onWheel)
      window.removeEventListener('blur', onBlur)
    }
  }, [subscribePhase])

  return <SwipeEdgeIndicator swipe={swipe} position="fixed" />
}
