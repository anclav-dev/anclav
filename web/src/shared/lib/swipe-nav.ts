/* 2-finger horizontal trackpad Back/Forward swipe recognizer and DOM scroll
   guard for the main window (`app/SwipeNavigation`).
   Native macOS phase mode (`onNativePhase`, driven by `NSEvent.phase` /
   `momentumPhase`) commits at 0 ms on `'ended'` (holding a 1-frame
   `pendingEnd` window if `'ended'` overtakes a final coalesced `wheel`) and
   ignores inertia without release timers or cooldown stalls; non-macOS falls
   back to JS release timers, flick detection, and idle/cooldown latching. */

export type SwipeDirection = 'back' | 'forward'
export type NativeSwipePhase = 'began' | 'ended' | 'cancelled' | 'momentum'

export type SwipeState = {
  direction: SwipeDirection | null
  /** Normalized progress in `[0, 1]` from `showThreshold` to `triggerThreshold`. */
  progress: number
  /** True once accumulated travel crosses `triggerThreshold` (commits on release). */
  ready: boolean
}

export type SwipeConfig = {
  /** Accumulated horizontal px before showing the edge chevron indicator. */
  showThreshold: number
  /** Accumulated horizontal px required to trigger Back/Forward on release. */
  triggerThreshold: number
  /** Minimum `|deltaX| / |deltaY|` ratio to count as horizontal intent. */
  dominanceRatio: number
  /** Quiet gap (ms) after fingers lift while ready before committing the swipe. */
  releaseMs: number
  /** Quiet gap (ms) treated as fingers lifted / inertia finished. */
  idleResetMs: number
  /** Minimum cooldown (ms) after triggering before another swipe can begin. */
  cooldownMs: number
}

/** Main app window gesture thresholds: browser-snappy, cancellable, inertia-proof. */
export const APP_SWIPE_CONFIG: SwipeConfig = {
  showThreshold: 10,
  triggerThreshold: 48,
  dominanceRatio: 1.25,
  releaseMs: 40,
  idleResetMs: 140,
  cooldownMs: 380,
}

/** Vertical movement (px) strong enough to cancel an in-flight horizontal gesture. */
const VERTICAL_CANCEL_PX = 6
const VERTICAL_DOMINANCE = 1.2
const CANCEL_PROGRESS_CUTOFF = 0.5
/** Cap accumulated travel past `triggerThreshold` so a short pull-back cancels cleanly. */
const MAX_ACCUM_RATIO = 1.35
/** Finger-lift deceleration detection at the start of the macOS inertia tail
 *  (very slow drags below peak wait for `finish()`). */
const FLICK_MIN_PEAK_PX = 10
const FLICK_MIN_DECEL_SAMPLES = 3
const FLICK_MIN_STRICT_DROPS = 2
const FLICK_TAIL_PEAK_RATIO = 0.55

/** Max grace window (ms) for a single in-flight vsync-coalesced `wheel` event
 *  arriving just after native macOS `'ended'`. */
export const NATIVE_PENDING_END_MS = 20

const IDLE_STATE: SwipeState = { direction: null, progress: 0, ready: false }

export type SwipeNavFlags = {
  canBack: boolean
  canForward: boolean
}

export type SwipeSample = SwipeNavFlags & {
  deltaX: number
  deltaY: number
  now: number
}

export type SwipeStep = {
  triggered: SwipeDirection | null
  state: SwipeState
}

export class SwipeGestureTracker {
  private readonly cfg: SwipeConfig
  private direction: SwipeDirection | null = null
  private accum = 0
  private peakAbsX = 0
  private prevSameDirAbsX: number | null = null
  private decelSamples = 0
  private strictDrops = 0
  private lastEventAt = -Infinity
  private latchedUntil = -Infinity
  private awaitingIdle = false
  private nativeActive = false
  private touchActive = false
  private inMomentum = false
  private pendingEnd = false

  constructor(config: SwipeConfig = APP_SWIPE_CONFIG) {
    this.cfg = config
  }

  /** True once any native AppKit `NSEvent.phase` transition has been observed. */
  isNativeActive(): boolean {
    return this.nativeActive
  }

  /** True while awaiting at most one in-flight vsync-coalesced `wheel` frame after `'ended'`. */
  isPendingEnd(): boolean {
    return this.pendingEnd
  }

  private resetVelocity(): void {
    this.peakAbsX = 0
    this.prevSameDirAbsX = null
    this.decelSamples = 0
    this.strictDrops = 0
  }

  private clearGesture(): void {
    this.direction = null
    this.accum = 0
    this.resetVelocity()
  }

  private canNavigate(dir: SwipeDirection, flags: SwipeNavFlags): boolean {
    return dir === 'back' ? flags.canBack : flags.canForward
  }

  private clampAccum(value: number): number {
    const maxAccum = this.cfg.triggerThreshold * MAX_ACCUM_RATIO
    if (this.direction === 'back') return Math.max(-maxAccum, value)
    if (this.direction === 'forward') return Math.min(maxAccum, value)
    return value
  }

  private trackVelocity(deltaX: number): boolean {
    const sameDir = (this.direction === 'back' && deltaX < 0)
      || (this.direction === 'forward' && deltaX > 0)
    if (!sameDir) {
      this.resetVelocity()
      return false
    }

    const absX = Math.abs(deltaX)
    if (absX > this.peakAbsX) {
      this.peakAbsX = absX
      this.decelSamples = 0
      this.strictDrops = 0
    } else if (this.prevSameDirAbsX !== null && absX < this.peakAbsX && absX <= this.prevSameDirAbsX) {
      this.decelSamples += 1
      if (absX < this.prevSameDirAbsX) this.strictDrops += 1
    } else {
      this.decelSamples = 0
      this.strictDrops = 0
    }
    this.prevSameDirAbsX = absX

    return this.peakAbsX >= FLICK_MIN_PEAK_PX
      && this.decelSamples >= FLICK_MIN_DECEL_SAMPLES
      && this.strictDrops >= FLICK_MIN_STRICT_DROPS
      && absX <= this.peakAbsX * FLICK_TAIL_PEAK_RATIO
  }

  state(): SwipeState {
    if (!this.direction) return IDLE_STATE
    const abs = Math.abs(this.accum)
    if (abs < this.cfg.showThreshold) return IDLE_STATE
    const span = Math.max(1, this.cfg.triggerThreshold - this.cfg.showThreshold)
    const progress = Math.min(1, (abs - this.cfg.showThreshold) / span)
    return { direction: this.direction, progress, ready: abs >= this.cfg.triggerThreshold }
  }

  reset(): SwipeState {
    this.clearGesture()
    this.touchActive = false
    this.pendingEnd = false
    return IDLE_STATE
  }

  /** Expires an awaited post-`'ended'` coalesced frame with no commit and latches inertia. */
  cancelPendingEnd(): SwipeState {
    this.pendingEnd = false
    this.touchActive = false
    this.inMomentum = true
    this.clearGesture()
    return IDLE_STATE
  }

  /** Handles native macOS `NSEvent.phase` / `momentumPhase` transitions:
   *  `'began'` starts a fresh touch immediately; `'ended'` commits at 0 ms if
   *  `ready`, or holds a 1-frame `pendingEnd` window if an active swipe awaits
   *  a final vsync-coalesced `wheel`; `'cancelled'` / `'momentum'` clear cleanly. */
  onNativePhase(phase: NativeSwipePhase, now: number, flags: SwipeNavFlags): SwipeStep {
    this.nativeActive = true
    this.lastEventAt = now
    if (phase === 'began') {
      this.clearGesture()
      this.touchActive = true
      this.inMomentum = false
      this.pendingEnd = false
      this.awaitingIdle = false
      this.latchedUntil = -Infinity
      return { triggered: null, state: IDLE_STATE }
    }
    if (phase === 'ended') {
      this.touchActive = false
      if (!this.awaitingIdle && this.direction && this.canNavigate(this.direction, flags)) {
        if (this.state().ready) {
          const triggered = this.direction
          this.cancelPendingEnd()
          return { triggered, state: IDLE_STATE }
        }
        this.pendingEnd = true
        this.inMomentum = false
        return { triggered: null, state: this.state() }
      }
      return { triggered: null, state: this.cancelPendingEnd() }
    }
    if (phase === 'cancelled') {
      this.touchActive = false
      this.inMomentum = false
      this.pendingEnd = false
      this.awaitingIdle = false
      this.clearGesture()
      return { triggered: null, state: IDLE_STATE }
    }
    return { triggered: null, state: this.cancelPendingEnd() }
  }

  /** Latches until the wheel stream goes idle (`gap >= idleResetMs`) and any
   *  optional `cooldownMs` elapses so horizontal scroller inertia never spills. */
  latch(now: number, cooldownMs = 0): SwipeState {
    this.clearGesture()
    this.pendingEnd = false
    this.lastEventAt = now
    this.latchedUntil = Math.max(this.latchedUntil, now + cooldownMs)
    this.awaitingIdle = true
    return IDLE_STATE
  }

  /** Commits the gesture if `ready` and still permitted (latching against any
   *  trailing inertia), otherwise resets cleanly without latching cooldown. */
  finish(now: number, flags: SwipeNavFlags): SwipeStep {
    if (this.direction && this.canNavigate(this.direction, flags) && this.state().ready) {
      const triggered = this.direction
      return { triggered, state: this.latch(now, this.cfg.cooldownMs) }
    }
    return { triggered: null, state: this.reset() }
  }

  feed(sample: SwipeSample): SwipeStep {
    const { deltaX, deltaY, now } = sample
    const gap = now - this.lastEventAt
    this.lastEventAt = now

    const resolvingPendingEnd = this.nativeActive && this.pendingEnd
    if (this.nativeActive) {
      if (this.inMomentum || this.awaitingIdle || (!this.touchActive && !resolvingPendingEnd)) {
        return { triggered: null, state: IDLE_STATE }
      }
    } else {
      if (this.awaitingIdle) {
        if (gap >= this.cfg.idleResetMs && now >= this.latchedUntil) {
          this.awaitingIdle = false
        } else {
          return { triggered: null, state: IDLE_STATE }
        }
      }
      if (gap >= this.cfg.idleResetMs) this.clearGesture()
    }

    const absX = Math.abs(deltaX)
    const absY = Math.abs(deltaY)
    const abort = () => (resolvingPendingEnd ? this.cancelPendingEnd() : this.reset())

    if (this.direction === null) {
      if (absX === 0 || absX <= absY * this.cfg.dominanceRatio) {
        return { triggered: null, state: IDLE_STATE }
      }
      const nextDir: SwipeDirection = deltaX < 0 ? 'back' : 'forward'
      if (!this.canNavigate(nextDir, sample)) return { triggered: null, state: IDLE_STATE }
      this.direction = nextDir
      this.accum = this.clampAccum(deltaX)
    } else {
      if (!this.canNavigate(this.direction, sample)) return { triggered: null, state: abort() }
      const current = this.state()
      if (absY > VERTICAL_CANCEL_PX && absY > absX * VERTICAL_DOMINANCE && current.progress < CANCEL_PROGRESS_CUTOFF) {
        return { triggered: null, state: abort() }
      }
      // Reversing back across 0 cancels cleanly instead of flipping direction mid-swipe.
      const nextAccum = this.accum + deltaX
      if ((this.direction === 'back' && nextAccum >= 0) || (this.direction === 'forward' && nextAccum <= 0)) {
        return { triggered: null, state: abort() }
      }
      this.accum = this.clampAccum(nextAccum)
    }

    if (this.nativeActive) {
      if (resolvingPendingEnd) {
        const next = this.state()
        const triggered = next.ready && next.direction && this.canNavigate(next.direction, sample)
          ? next.direction
          : null
        this.cancelPendingEnd()
        return { triggered, state: IDLE_STATE }
      }
      return { triggered: null, state: this.state() }
    }

    const flickReleased = this.trackVelocity(deltaX)
    const nextState = this.state()
    if (flickReleased && nextState.ready && nextState.direction) {
      const triggered = nextState.direction
      return { triggered, state: this.latch(now, this.cfg.cooldownMs) }
    }

    return { triggered: null, state: nextState }
  }
}

const IGNORED_TARGET_SELECTOR = [
  '[data-browser-surface]',
  '[data-terminal]',
  '[data-terminal-host]',
  '[data-swipe-ignore]',
  'input',
  'textarea',
  'select',
  '[contenteditable=""]',
  '[contenteditable="true"]',
  '[role="slider"]',
  '[role="dialog"]',
  '[role="alertdialog"]',
  '[data-slot="dialog-popup"]',
  '[data-slot="alert-dialog-popup"]',
  '[data-slot="menu-popup"]',
  '[data-slot="popover-popup"]',
  '[data-slot="select-popup"]',
].join(', ')

const OPEN_MODAL_SELECTOR = [
  '[role="dialog"]',
  '[role="alertdialog"]',
  '[data-slot="dialog-popup"]',
  '[data-slot="alert-dialog-popup"]',
].join(', ')

/** Returns true if any ancestor of `target` can scroll horizontally in the
 *  direction of `deltaX` (`overflow-x: auto|scroll` and overflowing). */
export function hasHorizontalScrollableAncestor(target: EventTarget | null, deltaX: number): boolean {
  let el: Element | null = target instanceof Element
    ? target
    : target instanceof Node
      ? target.parentElement
      : null
  while (el) {
    if (el instanceof HTMLElement && el.scrollWidth > el.clientWidth + 1) {
      const overflowX = getComputedStyle(el).overflowX
      if (overflowX === 'auto' || overflowX === 'scroll') {
        if (deltaX < 0 && el.scrollLeft > 0) return true
        if (deltaX > 0 && el.scrollLeft + el.clientWidth < el.scrollWidth - 1) return true
      }
    }
    el = el.parentElement
  }
  return false
}

/** Returns true when `target` is inside a surface/control/popup that owns its
 *  own pointer/wheel interactions, or when a modal dialog is open. */
export function hasBlockedSwipeContext(
  target: EventTarget | null,
  doc: Document | null = typeof document !== 'undefined' ? document : null,
): boolean {
  if (doc && doc.querySelector(OPEN_MODAL_SELECTOR) !== null) return true
  const start: Element | null = target instanceof Element
    ? target
    : target instanceof Node
      ? target.parentElement
      : null
  return start !== null && start.closest(IGNORED_TARGET_SELECTOR) !== null
}

/** Strict guard for main-window Back/Forward swipe: returns true when the
 *  event belongs to an interactive surface, modal/popup, editable field, or
 *  horizontally scrollable ancestor and must NOT be hijacked. */
export function shouldIgnoreSwipeTarget(
  target: EventTarget | null,
  deltaX: number,
  doc: Document | null = typeof document !== 'undefined' ? document : null,
): boolean {
  return hasBlockedSwipeContext(target, doc) || hasHorizontalScrollableAncestor(target, deltaX)
}
