/* Pure state-machine tests for 2-finger trackpad Back/Forward navigation:
   - `SwipeGestureTracker` (commit-on-release `finish()`, clamped pull-back
     cancellation, brisk flick deceleration vs normal drag / flat creep /
     zero-delta pause, mid-gesture & release availability gating, inertia
     latch & cooldown, vertical interruption);
   - `NavHistory` stack transitions. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { APP_SWIPE_CONFIG, SwipeGestureTracker } from '../src/shared/lib/swipe-nav.ts'
import {
  canStepBack, canStepForward, createNavHistory, MAX_NAV_HISTORY, pushNavHistory, stepNavHistory,
  syncNavHistory,
} from '../src/app/nav-history.ts'

const BOTH = { canBack: true, canForward: true }

describe('SwipeGestureTracker', () => {
  it('marks ready on threshold during feed(), commits on finish(), and latches trailing inertia', () => {
    const tracker = new SwipeGestureTracker(APP_SWIPE_CONFIG)
    let now = 1000
    let step = tracker.feed({ deltaX: -8, deltaY: 0, now, ...BOTH })
    assert.equal(step.triggered, null)
    assert.equal(step.state.direction, null)

    now += 16
    step = tracker.feed({ deltaX: -22, deltaY: 2, now, ...BOTH })
    assert.equal(step.triggered, null)
    assert.equal(step.state.direction, 'back')
    assert.equal(step.state.ready, false)
    assert.ok(step.state.progress > 0 && step.state.progress < 1)

    now += 16
    step = tracker.feed({ deltaX: -32, deltaY: 0, now, ...BOTH })
    assert.equal(step.triggered, null, 'crossing threshold must not trigger before release')
    assert.equal(step.state.direction, 'back')
    assert.equal(step.state.progress, 1)
    assert.equal(step.state.ready, true)

    now += APP_SWIPE_CONFIG.releaseMs
    const done = tracker.finish(now, BOTH)
    assert.equal(done.triggered, 'back')
    assert.equal(done.state.direction, null)

    for (let i = 0; i < 40; i++) {
      now += 30
      step = tracker.feed({ deltaX: -40, deltaY: 0, now, ...BOTH })
      assert.equal(step.triggered, null, `inertial frame ${i} must not re-trigger`)
      assert.equal(step.state.direction, null)
    }

    now += APP_SWIPE_CONFIG.idleResetMs + 20
    step = tracker.feed({ deltaX: 90, deltaY: 0, now, ...BOTH })
    assert.equal(step.triggered, null)
    assert.equal(step.state.ready, true)
    assert.equal(tracker.finish(now + APP_SWIPE_CONFIG.releaseMs, BOTH).triggered, 'forward')
  })

  it('cancels on pull-back below threshold and clamps long swipes so short pull-back cancels', () => {
    const tracker = new SwipeGestureTracker(APP_SWIPE_CONFIG)
    let now = 2000
    // Swipe far past threshold (-350 px raw); accum clamps to -48 * 1.35 = -64.8 px.
    for (let i = 0; i < 7; i++) {
      const step = tracker.feed({ deltaX: -50, deltaY: 0, now, ...BOTH })
      assert.equal(step.triggered, null)
      now += 16
    }
    assert.equal(tracker.state().ready, true)

    // Short +25 px pull-back drops -64.8 -> -39.8 (< 48), clearing ready cleanly.
    const pulled = tracker.feed({ deltaX: 25, deltaY: 0, now, ...BOTH })
    assert.equal(pulled.triggered, null)
    assert.equal(pulled.state.direction, 'back')
    assert.equal(pulled.state.ready, false)
    assert.ok(pulled.state.progress > 0 && pulled.state.progress < 1)

    const released = tracker.finish(now + APP_SWIPE_CONFIG.idleResetMs, BOTH)
    assert.equal(released.triggered, null)
    assert.equal(released.state.direction, null)

    // Reversing all the way past 0 cancels without flipping direction.
    now += 300
    tracker.feed({ deltaX: -40, deltaY: 0, now, ...BOTH })
    const cancelled = tracker.feed({ deltaX: 60, deltaY: 0, now: now + 16, ...BOTH })
    assert.equal(cancelled.triggered, null)
    assert.equal(cancelled.state.direction, null)
    assert.equal(cancelled.state.progress, 0)
  })

  it('commits normal macOS swipes and brisk flicks at the start of inertia and swallows the tail', () => {
    const tracker = new SwipeGestureTracker(APP_SWIPE_CONFIG)
    let now = 2500
    // Normal swipe: peak 10 px, crosses 56 px, then lifts -> 10 -> 8 -> 6 -> 5 -> 4 -> 3 -> 2 -> 1.
    // Commits on -5 (3rd decel sample, >= 2 strict drops, <= 55% of peak) without waiting out the tail.
    for (const deltaX of [-8, -10, -10, -10, -10, -10, -8, -6]) {
      const step = tracker.feed({ deltaX, deltaY: 0, now, ...BOTH })
      assert.equal(step.triggered, null)
      now += 16
    }
    const commit = tracker.feed({ deltaX: -5, deltaY: 0, now, ...BOTH })
    assert.equal(commit.triggered, 'back')
    assert.equal(commit.state.direction, null)

    for (const deltaX of [-4, -3, -2, -2, -1, -1, -1, -1, -1]) {
      now += 24
      const tail = tracker.feed({ deltaX, deltaY: 0, now, ...BOTH })
      assert.equal(tail.triggered, null)
      assert.equal(tail.state.direction, null)
    }

    // Brisk flick (peak 26 -> 22 -> 17 -> 13) commits on -13 (<= 26 * 0.55) right after lift.
    now += APP_SWIPE_CONFIG.cooldownMs + APP_SWIPE_CONFIG.idleResetMs + 20
    for (const deltaX of [-18, -26, -22, -17]) {
      const step = tracker.feed({ deltaX, deltaY: 0, now, ...BOTH })
      assert.equal(step.triggered, null)
      now += 16
    }
    assert.equal(tracker.feed({ deltaX: -13, deltaY: 0, now, ...BOTH }).triggered, 'back')
    for (let i = 0; i < 25; i++) {
      now += 20
      const tail = tracker.feed({ deltaX: -4, deltaY: 0, now, ...BOTH })
      assert.equal(tail.triggered, null)
      assert.equal(tail.state.direction, null)
    }
  })

  it('rejects 1-drop mid-drag plateaus, slow-drag decel before pull-back, and deltaX === 0 pauses', () => {
    const tracker = new SwipeGestureTracker(APP_SWIPE_CONFIG)
    let now = 2800
    // 1-drop mid-drag plateau (-25 -> -18 -> -18 and -25 -> -10 -> -10 -> -10) must NOT commit.
    for (const deltaX of [-25, -25, -25, -18, -18, -18]) {
      const step = tracker.feed({ deltaX, deltaY: 0, now, ...BOTH })
      assert.equal(step.triggered, null, '1-drop mid-drag plateau must not commit')
      now += 16
    }
    assert.equal(tracker.state().ready, true)
    tracker.reset()

    now += APP_SWIPE_CONFIG.idleResetMs + 20
    for (const deltaX of [-25, -25, -25, -10, -10, -10]) {
      const step = tracker.feed({ deltaX, deltaY: 0, now, ...BOTH })
      assert.equal(step.triggered, null, 'single drop followed by flat plateau lacks 2 strict drops')
      now += 16
    }
    assert.equal(tracker.state().ready, true)
    tracker.reset()

    // Slow careful drag (peak 8 < 10) slowing down must wait for finish() and allow pull-back cancel.
    now += APP_SWIPE_CONFIG.idleResetMs + 20
    for (const deltaX of [-6, -8, -8, -8, -8, -8, -8, -8, -6, -4, -2, -1]) {
      const step = tracker.feed({ deltaX, deltaY: 0, now, ...BOTH })
      assert.equal(step.triggered, null, 'slow drag below flick peak must wait for release')
      now += 16
    }
    assert.equal(tracker.state().ready, true)
    assert.equal(tracker.finish(now + APP_SWIPE_CONFIG.releaseMs, BOTH).triggered, 'back')

    // Slow drag decelerating then pulling back cancels cleanly without triggering.
    now += APP_SWIPE_CONFIG.cooldownMs + APP_SWIPE_CONFIG.idleResetMs + 20
    for (const deltaX of [-6, -8, -8, -8, -8, -8, -8, -8, -6, -4]) {
      const step = tracker.feed({ deltaX, deltaY: 0, now, ...BOTH })
      assert.equal(step.triggered, null)
      now += 16
    }
    assert.equal(tracker.state().ready, true)
    const backedOff = tracker.feed({ deltaX: 25, deltaY: 0, now, ...BOTH })
    assert.equal(backedOff.triggered, null)
    assert.equal(backedOff.state.ready, false)
    assert.equal(tracker.finish(now + APP_SWIPE_CONFIG.idleResetMs, BOTH).triggered, null)

    // A deltaX === 0 pause clears the earlier peak so subsequent slow decel never inherits it.
    now += APP_SWIPE_CONFIG.idleResetMs + 20
    for (const deltaX of [-30, -30, 0, -8, -6, -4, -2]) {
      const step = tracker.feed({ deltaX, deltaY: 0, now, ...BOTH })
      assert.equal(step.triggered, null, 'pause at deltaX === 0 must clear prior peak')
      now += 16
    }
    assert.equal(tracker.state().ready, true)
    assert.equal(tracker.finish(now + APP_SWIPE_CONFIG.releaseMs, BOTH).triggered, 'back')
  })

  it('cancels immediately when availability flips false mid-gesture or on finish() without latching cooldown', () => {
    const tracker = new SwipeGestureTracker(APP_SWIPE_CONFIG)
    let now = 3000
    const blocked = tracker.feed({ deltaX: -140, deltaY: 0, now, canBack: false, canForward: true })
    assert.equal(blocked.triggered, null)
    assert.equal(blocked.state.direction, null)

    // Mid-gesture availability drop in feed() resets cleanly.
    now += 200
    tracker.feed({ deltaX: -60, deltaY: 0, now, ...BOTH })
    assert.equal(tracker.state().direction, 'back')
    now += 16
    const revokedMid = tracker.feed({ deltaX: -30, deltaY: 0, now, canBack: false, canForward: true })
    assert.equal(revokedMid.triggered, null)
    assert.equal(revokedMid.state.direction, null)

    // Availability drop before finish() cancels without latching cooldown.
    now += 200
    tracker.feed({ deltaX: -130, deltaY: 0, now, ...BOTH })
    assert.equal(tracker.state().ready, true)
    now += APP_SWIPE_CONFIG.releaseMs
    const revokedFinish = tracker.finish(now, { canBack: false, canForward: true })
    assert.equal(revokedFinish.triggered, null)
    assert.equal(revokedFinish.state.direction, null)

    // Since finish() did NOT latch cooldown, an immediate valid forward swipe works right away.
    now += 20
    const next = tracker.feed({ deltaX: 130, deltaY: 0, now, canBack: false, canForward: true })
    assert.equal(next.state.direction, 'forward')
    assert.equal(next.state.ready, true)
    assert.equal(tracker.finish(now + APP_SWIPE_CONFIG.releaseMs, { canBack: false, canForward: true }).triggered, 'forward')

    // Dominant vertical scroll still cancels before half progress.
    now += APP_SWIPE_CONFIG.cooldownMs + APP_SWIPE_CONFIG.idleResetMs + 20
    tracker.feed({ deltaX: 24, deltaY: 0, now, canBack: false, canForward: true })
    assert.equal(tracker.state().direction, 'forward')
    const interrupted = tracker.feed({ deltaX: 2, deltaY: 20, now: now + 16, canBack: false, canForward: true })
    assert.equal(interrupted.state.direction, null)
  })

  it('commits native macOS swipes at 0 ms on ended, ignores momentum, cancels on pull-back/cancelled, and allows rapid back-to-back swipes', () => {
    const tracker = new SwipeGestureTracker(APP_SWIPE_CONFIG)
    let now = 5000

    // 1. Gentle 50 px swipe commits at exact 0 ms on 'ended' without waiting for timers.
    tracker.onNativePhase('began', now, BOTH)
    assert.equal(tracker.isNativeActive(), true)
    for (const deltaX of [-18, -16, -16]) {
      now += 16
      const step = tracker.feed({ deltaX, deltaY: 0, now, ...BOTH })
      assert.equal(step.triggered, null)
    }
    assert.equal(tracker.state().ready, true)
    const gentleDone = tracker.onNativePhase('ended', now, BOTH)
    assert.equal(gentleDone.triggered, 'back')
    assert.equal(gentleDone.state.direction, null)

    // 2. Fast swipe commits at 0 ms on 'ended' and ignores 50 subsequent momentum inertia ticks.
    now += 8
    tracker.onNativePhase('began', now, BOTH)
    for (const deltaX of [-24, -36, -28, -18, -10]) {
      now += 8
      const step = tracker.feed({ deltaX, deltaY: 0, now, ...BOTH })
      assert.equal(step.triggered, null, 'native mode waits for exact ended instead of early flick heuristic')
    }
    assert.equal(tracker.onNativePhase('ended', now, BOTH).triggered, 'back')
    tracker.onNativePhase('momentum', now, BOTH)
    for (let i = 0; i < 50; i++) {
      now += 16
      const inertia = tracker.feed({ deltaX: -20, deltaY: 0, now, ...BOTH })
      assert.equal(inertia.triggered, null, `momentum frame ${i} must never trigger`)
      assert.equal(inertia.state.direction, null)
    }

    // 3. Rapid back-to-back swipes (began -> ended -> began -> ended) work with 0 ms cooldown stall.
    now += 10
    tracker.onNativePhase('began', now, BOTH)
    tracker.feed({ deltaX: 52, deltaY: 0, now: now + 8, ...BOTH })
    assert.equal(tracker.onNativePhase('ended', now + 8, BOTH).triggered, 'forward')
    now += 16
    tracker.onNativePhase('began', now, BOTH)
    tracker.feed({ deltaX: -52, deltaY: 0, now: now + 8, ...BOTH })
    assert.equal(tracker.onNativePhase('ended', now + 8, BOTH).triggered, 'back')

    // 4. Pull-back below 48 px before 'ended' cancels cleanly.
    now += 16
    tracker.onNativePhase('began', now, BOTH)
    tracker.feed({ deltaX: -120, deltaY: 0, now: now + 8, ...BOTH })
    assert.equal(tracker.state().ready, true)
    const pulled = tracker.feed({ deltaX: 25, deltaY: 0, now: now + 16, ...BOTH })
    assert.equal(pulled.state.ready, false)
    assert.equal(tracker.onNativePhase('ended', now + 16, BOTH).triggered, null)

    // 5. 'cancelled' resets cleanly to idle and next 'began' starts fresh.
    now += 16
    tracker.onNativePhase('began', now, BOTH)
    tracker.feed({ deltaX: -60, deltaY: 0, now: now + 8, ...BOTH })
    assert.equal(tracker.state().ready, true)
    const cancelled = tracker.onNativePhase('cancelled', now + 8, BOTH)
    assert.equal(cancelled.triggered, null)
    assert.equal(cancelled.state.direction, null)
    assert.equal(tracker.feed({ deltaX: -60, deltaY: 0, now: now + 16, ...BOTH }).state.direction, null)

    // 6. 'ended' arriving before final vsync-coalesced wheel that crosses ready commits once and latches inertia.
    now += 16
    tracker.onNativePhase('began', now, BOTH)
    tracker.feed({ deltaX: -32, deltaY: 0, now: now + 8, ...BOTH })
    assert.equal(tracker.state().ready, false)
    const pending = tracker.onNativePhase('ended', now + 10, BOTH)
    assert.equal(pending.triggered, null)
    assert.equal(tracker.isPendingEnd(), true)
    const coalesced = tracker.feed({ deltaX: -24, deltaY: 0, now: now + 16, ...BOTH })
    assert.equal(coalesced.triggered, 'back')
    assert.equal(coalesced.state.direction, null)
    assert.equal(tracker.isPendingEnd(), false)
    assert.equal(tracker.feed({ deltaX: -40, deltaY: 0, now: now + 24, ...BOTH }).triggered, null)

    // 7. 'ended' with no qualifying wheel (cancelled by 'momentum' or timeout) clears with zero navigation.
    now += 32
    tracker.onNativePhase('began', now, BOTH)
    tracker.feed({ deltaX: -30, deltaY: 0, now: now + 8, ...BOTH })
    tracker.onNativePhase('ended', now + 10, BOTH)
    assert.equal(tracker.isPendingEnd(), true)
    assert.equal(tracker.onNativePhase('momentum', now + 12, BOTH).state.direction, null)
    assert.equal(tracker.isPendingEnd(), false)
    assert.equal(tracker.feed({ deltaX: -40, deltaY: 0, now: now + 16, ...BOTH }).triggered, null)

    now += 32
    tracker.onNativePhase('began', now, BOTH)
    tracker.feed({ deltaX: -30, deltaY: 0, now: now + 8, ...BOTH })
    tracker.onNativePhase('ended', now + 10, BOTH)
    assert.equal(tracker.cancelPendingEnd().direction, null)
    assert.equal(tracker.feed({ deltaX: -40, deltaY: 0, now: now + 16, ...BOTH }).triggered, null)
  })
})

describe('NavHistory', () => {
  it('tracks visited views, supports back/forward, truncates forward branch on push, and caps size', () => {
    let h0 = createNavHistory('')
    assert.equal(canStepBack(h0), false)
    assert.equal(canStepForward(h0), false)

    h0 = pushNavHistory(h0, '#profile/work/overview')
    h0 = pushNavHistory(h0, '#profile/work/network')
    h0 = pushNavHistory(h0, '#settings/appearance')
    assert.equal(canStepBack(h0), true)
    assert.equal(canStepForward(h0), false)

    const back1 = stepNavHistory(h0, -1)
    assert.equal(back1.hash, '#profile/work/network')
    assert.equal(canStepForward(back1.history), true)

    const back2 = stepNavHistory(back1.history, -1)
    assert.equal(back2.hash, '#profile/work/overview')

    const fwd = stepNavHistory(back2.history, 1)
    assert.equal(fwd.hash, '#profile/work/network')

    const branched = pushNavHistory(fwd.history, '#settings/general')
    assert.equal(canStepForward(branched), false)
    assert.deepEqual(branched.entries, ['', '#profile/work/overview', '#profile/work/network', '#settings/general'])

    const synced = syncNavHistory(branched, '#profile/work/overview', 1)
    assert.equal(synced.index, 1)

    let big = createNavHistory('')
    for (let i = 1; i <= MAX_NAV_HISTORY + 25; i++) {
      big = pushNavHistory(big, `#profile/p${i}/overview`)
    }
    assert.equal(big.entries.length, MAX_NAV_HISTORY)
    assert.equal(big.index, MAX_NAV_HISTORY - 1)
  })
})
