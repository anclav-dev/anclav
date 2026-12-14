/* UI and DOM tests for 2-finger trackpad Back/Forward navigation:
   - `SwipeNavigation` regressions: release timer commit & C -> B -> A inertia
     latch, dialog mounting after fingers lift (no follow-up wheel event),
     live `canBack` drop before release timer fires, pull-back cancel,
     Shift+wheel & non-pixel filtering, edge-boundary horizontal scroll latch;
   - `shouldIgnoreSwipeTarget` / `hasHorizontalScrollableAncestor` DOM guards;
   - `SwipeEdgeIndicator` rendering, ready detent, and reduced-motion behavior. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it, type TestContext } from 'node:test'
import { useState } from 'react'

import { act, h, renderUi } from './render.ts'
import {
  APP_SWIPE_CONFIG, hasHorizontalScrollableAncestor, NATIVE_PENDING_END_MS,
  type NativeSwipePhase, shouldIgnoreSwipeTarget,
} from '../src/shared/lib/swipe-nav.ts'
import { SwipeEdgeIndicator } from '../src/shared/ui/swipe-edge-indicator.tsx'
import { SwipeNavigation, type SwipePhaseSubscriber } from '../src/app/SwipeNavigation.tsx'

afterEach(() => {
  document.body.innerHTML = ''
  delete document.documentElement.dataset.motion
})

function withFakeClock(t: TestContext, initial: number, fn: (advance: (ms: number) => void) => void) {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  const realNow = performance.now.bind(performance)
  let current = initial
  performance.now = () => current
  try {
    fn(ms => {
      current += ms
      act(() => { t.mock.timers.tick(ms) })
    })
  } finally {
    performance.now = realNow
  }
}

function makeScroller(scrollLeft: number) {
  const scroller = document.createElement('div')
  scroller.style.overflowX = 'auto'
  Object.defineProperty(scroller, 'clientWidth', { value: 300, configurable: true })
  Object.defineProperty(scroller, 'scrollWidth', { value: 900, configurable: true })
  Object.defineProperty(scroller, 'scrollLeft', { value: scrollLeft, writable: true, configurable: true })
  const cell = document.createElement('span')
  scroller.appendChild(cell)
  document.body.appendChild(scroller)
  return { scroller, cell }
}

function sendWheel(target: EventTarget, init: WheelEventInit) {
  act(() => {
    const ev = new WheelEvent('wheel', { bubbles: true, cancelable: true, deltaMode: 0, ...init })
    // Happy DOM's WheelEvent constructor drops MouseEventInit modifier keys.
    for (const key of ['shiftKey', 'ctrlKey', 'altKey', 'metaKey'] as const) {
      if (init[key] !== undefined) Object.defineProperty(ev, key, { value: init[key] })
    }
    target.dispatchEvent(ev)
  })
}

describe('SwipeNavigation regressions', () => {
  it('commits on release, preserves inertia latch across C -> B prop flip, and cancels if dialog mounts after lift', t => {
    withFakeClock(t, 10_000, advance => {
      let backCount = 0
      function Harness({ onStepBack }: { onStepBack: () => void }) {
        const [index, setIndex] = useState(2) // A(0) -> B(1) -> C(2)
        return h(SwipeNavigation, {
          canBack: index > 0,
          canForward: index < 2,
          onBack: () => { onStepBack(); setIndex(i => Math.max(0, i - 1)) },
          onForward: () => setIndex(i => Math.min(2, i + 1)),
        })
      }
      renderUi(h(Harness, { onStepBack: () => { backCount += 1 } }))
      const body = document.createElement('div')
      document.body.appendChild(body)

      sendWheel(body, { deltaX: -70, deltaY: 0 })
      advance(16)
      sendWheel(body, { deltaX: -70, deltaY: 0 })
      assert.equal(backCount, 0)
      assert.equal(document.querySelector<HTMLElement>('[data-slot="swipe-edge-indicator"]')?.dataset.ready, 'true')

      advance(APP_SWIPE_CONFIG.releaseMs)
      assert.equal(backCount, 1)
      assert.equal(document.querySelector('[data-slot="swipe-edge-indicator"]'), null)

      for (let i = 0; i < 30; i++) {
        advance(30)
        sendWheel(body, { deltaX: -50, deltaY: 0 })
      }
      assert.equal(backCount, 1)

      // Dialog opens AFTER fingers lift (with NO follow-up wheel event): release timer must NOT trigger.
      advance(APP_SWIPE_CONFIG.cooldownMs + 50)
      sendWheel(body, { deltaX: -140, deltaY: 0 })
      assert.equal(document.querySelector<HTMLElement>('[data-slot="swipe-edge-indicator"]')?.dataset.ready, 'true')
      const dialog = document.createElement('div')
      dialog.setAttribute('role', 'dialog')
      document.body.appendChild(dialog)
      advance(APP_SWIPE_CONFIG.releaseMs + 50)
      assert.equal(backCount, 1)
      assert.equal(document.querySelector('[data-slot="swipe-edge-indicator"]'), null)
    })
  })

  it('aborts release commit if canBack becomes false before release timer fires', t => {
    withFakeClock(t, 15_000, advance => {
      let backCount = 0
      const { rerender } = renderUi(h(SwipeNavigation, {
        canBack: true,
        canForward: true,
        onBack: () => { backCount += 1 },
        onForward: () => {},
      }))
      const body = document.createElement('div')
      document.body.appendChild(body)

      sendWheel(body, { deltaX: -140, deltaY: 0 })
      rerender(h(SwipeNavigation, {
        canBack: false,
        canForward: true,
        onBack: () => { backCount += 1 },
        onForward: () => {},
      }))
      advance(APP_SWIPE_CONFIG.releaseMs + 20)
      assert.equal(backCount, 0)
      assert.equal(document.querySelector('[data-slot="swipe-edge-indicator"]'), null)
    })
  })

  it('cancels pull-back in SwipeNavigation and ignores Shift+wheel and non-pixel wheel events', t => {
    withFakeClock(t, 20_000, advance => {
      let triggered = 0
      renderUi(h(SwipeNavigation, {
        canBack: true,
        canForward: true,
        onBack: () => { triggered += 1 },
        onForward: () => { triggered += 1 },
      }))
      const body = document.createElement('div')
      document.body.appendChild(body)

      sendWheel(body, { deltaX: -140, deltaY: 0 })
      advance(16)
      sendWheel(body, { deltaX: 50, deltaY: 0 })
      advance(APP_SWIPE_CONFIG.idleResetMs + 20)
      assert.equal(triggered, 0)

      sendWheel(body, { deltaX: -150, deltaY: 0, shiftKey: true, deltaMode: 0 })
      advance(200)
      sendWheel(body, { deltaX: -150, deltaY: 0, deltaMode: 1 })
      advance(200)
      sendWheel(body, { deltaX: 150, deltaY: 0, deltaMode: 2 })
      advance(200)
      assert.equal(triggered, 0)
    })
  })

  it('latches until idle when horizontal scroller hits its edge so 1000ms inertia never spills into Back', t => {
    withFakeClock(t, 30_000, advance => {
      let backCount = 0
      renderUi(h(SwipeNavigation, {
        canBack: true,
        canForward: true,
        onBack: () => { backCount += 1 },
        onForward: () => {},
      }))

      const { scroller, cell } = makeScroller(40)
      sendWheel(cell, { deltaX: -40, deltaY: 0 })
      scroller.scrollLeft = 0
      for (let i = 0; i < 35; i++) {
        advance(30)
        sendWheel(cell, { deltaX: -45, deltaY: 0 })
      }
      assert.equal(backCount, 0, 'edge inertia from scrolled container must never trigger Back')

      advance(APP_SWIPE_CONFIG.idleResetMs + 20)
      sendWheel(cell, { deltaX: -140, deltaY: 0 })
      assert.equal(backCount, 0)
      advance(APP_SWIPE_CONFIG.releaseMs)
      assert.equal(backCount, 1)
    })
  })

  it('commits a natural macOS 2-finger swipe on the first inertia drop without waiting for full decay', t => {
    withFakeClock(t, 40_000, advance => {
      let backCount = 0
      renderUi(h(SwipeNavigation, {
        canBack: true,
        canForward: true,
        onBack: () => { backCount += 1 },
        onForward: () => {},
      }))
      const body = document.createElement('div')
      document.body.appendChild(body)

      for (const deltaX of [-8, -10, -10, -10, -10, -10, -8, -6]) {
        sendWheel(body, { deltaX, deltaY: 0 })
        advance(16)
      }
      assert.equal(backCount, 0)
      sendWheel(body, { deltaX: -5, deltaY: 0 })
      assert.equal(backCount, 1, 'normal swipe commits at start of inertia without waiting out 600ms tail')
      assert.equal(document.querySelector('[data-slot="swipe-edge-indicator"]'), null)

      for (const deltaX of [-4, -3, -2, -2, -1, -1, -1]) {
        advance(20)
        sendWheel(body, { deltaX, deltaY: 0 })
      }
      assert.equal(backCount, 1)
    })
  })

  it('commits native macOS swipes at 0 ms on ended, ignores momentum, cancels on pull-back/cancelled/modal, and allows rapid back-to-back swipes', t => {
    withFakeClock(t, 50_000, advance => {
      let listener: ((phase: NativeSwipePhase) => void) | null = null
      const subscribePhase: SwipePhaseSubscriber = fn => {
        listener = fn
        return () => { listener = null }
      }
      const sendPhase = (phase: NativeSwipePhase) => {
        act(() => { listener?.(phase) })
      }

      const history: string[] = []
      function Harness() {
        const [index, setIndex] = useState(2)
        return h(SwipeNavigation, {
          canBack: index > 0,
          canForward: index < 2,
          subscribePhase,
          onBack: () => { history.push('back'); setIndex(i => Math.max(0, i - 1)) },
          onForward: () => { history.push('forward'); setIndex(i => Math.min(2, i + 1)) },
        })
      }
      renderUi(h(Harness))
      const body = document.createElement('div')
      document.body.appendChild(body)

      // Gentle 50 px swipe commits immediately at 0 ms on 'ended' (no advance() needed).
      sendPhase('began')
      sendWheel(body, { deltaX: -20, deltaY: 0 })
      sendWheel(body, { deltaX: -30, deltaY: 0 })
      assert.equal(history.length, 0)
      assert.equal(document.querySelector<HTMLElement>('[data-slot="swipe-edge-indicator"]')?.dataset.ready, 'true')
      sendPhase('ended')
      assert.deepEqual(history, ['back'])
      assert.equal(document.querySelector('[data-slot="swipe-edge-indicator"]'), null)

      // 50 subsequent momentum inertia ticks never re-trigger.
      sendPhase('momentum')
      for (let i = 0; i < 50; i++) {
        advance(16)
        sendWheel(body, { deltaX: -30, deltaY: 0 })
      }
      assert.deepEqual(history, ['back'])

      // Rapid back-to-back swipe immediately after works with 0 ms cooldown wait.
      sendPhase('began')
      sendWheel(body, { deltaX: -52, deltaY: 0 })
      sendPhase('ended')
      assert.deepEqual(history, ['back', 'back'])

      // Pull-back below 48 px before 'ended' cancels cleanly.
      sendPhase('began')
      sendWheel(body, { deltaX: 120, deltaY: 0 })
      sendWheel(body, { deltaX: -30, deltaY: 0 })
      sendPhase('ended')
      assert.deepEqual(history, ['back', 'back'])

      // 'cancelled' resets cleanly without triggering.
      sendPhase('began')
      sendWheel(body, { deltaX: 60, deltaY: 0 })
      sendPhase('cancelled')
      assert.deepEqual(history, ['back', 'back'])
      assert.equal(document.querySelector('[data-slot="swipe-edge-indicator"]'), null)

      // 'ended' arrives before final coalesced wheel crossing 48 px -> commits once and ignores momentum.
      sendPhase('began')
      sendWheel(body, { deltaX: 30, deltaY: 0 })
      sendPhase('ended')
      assert.deepEqual(history, ['back', 'back'])
      advance(8)
      sendWheel(body, { deltaX: 24, deltaY: 0 })
      assert.deepEqual(history, ['back', 'back', 'forward'])
      assert.equal(document.querySelector('[data-slot="swipe-edge-indicator"]'), null)
      sendWheel(body, { deltaX: 40, deltaY: 0 })
      assert.deepEqual(history, ['back', 'back', 'forward'])

      // 'ended' with no qualifying wheel expires cleanly at NATIVE_PENDING_END_MS; 'momentum' also cancels it.
      sendPhase('began')
      sendWheel(body, { deltaX: 28, deltaY: 0 })
      sendPhase('ended')
      advance(NATIVE_PENDING_END_MS)
      assert.deepEqual(history, ['back', 'back', 'forward'])
      assert.equal(document.querySelector('[data-slot="swipe-edge-indicator"]'), null)

      sendPhase('began')
      sendWheel(body, { deltaX: 28, deltaY: 0 })
      sendPhase('ended')
      sendPhase('momentum')
      sendWheel(body, { deltaX: 40, deltaY: 0 })
      assert.deepEqual(history, ['back', 'back', 'forward'])

      // Open modal dialog before 'ended' aborts commit.
      sendPhase('began')
      sendWheel(body, { deltaX: 60, deltaY: 0 })
      const dialog = document.createElement('div')
      dialog.setAttribute('role', 'dialog')
      document.body.appendChild(dialog)
      sendPhase('ended')
      assert.deepEqual(history, ['back', 'back', 'forward'])
    })
  })
})

describe('DOM swipe guards', () => {
  it('blocks browser surface, terminal, form controls, sliders, and open dialogs', () => {
    const mount = (tag: string, attr?: [string, string], childTag?: string) => {
      const el = document.createElement(tag)
      if (attr) el.setAttribute(attr[0], attr[1])
      document.body.appendChild(el)
      if (!childTag) return el
      const child = document.createElement(childTag)
      el.appendChild(child)
      return child
    }
    assert.equal(shouldIgnoreSwipeTarget(mount('div', ['data-browser-surface', ''], 'canvas'), -30), true)
    assert.equal(shouldIgnoreSwipeTarget(mount('div', ['data-terminal-host', ''], 'span'), -30), true)
    assert.equal(shouldIgnoreSwipeTarget(mount('input'), -30), true)
    assert.equal(shouldIgnoreSwipeTarget(mount('div', ['role', 'slider']), 30), true)
    const plain = mount('div')
    assert.equal(shouldIgnoreSwipeTarget(plain, -30), false)
    mount('div', ['role', 'dialog'])
    assert.equal(shouldIgnoreSwipeTarget(plain, -30), true)
  })

  it('blocks when an ancestor can scroll horizontally in the gesture direction', () => {
    const { scroller, cell } = makeScroller(100)
    assert.equal(hasHorizontalScrollableAncestor(cell, -20), true)
    assert.equal(hasHorizontalScrollableAncestor(cell, 20), true)

    scroller.scrollLeft = 0
    assert.equal(hasHorizontalScrollableAncestor(cell, 20), true)
    assert.equal(hasHorizontalScrollableAncestor(cell, -20), false)

    scroller.scrollLeft = 600
    assert.equal(hasHorizontalScrollableAncestor(cell, -20), true)
    assert.equal(hasHorizontalScrollableAncestor(cell, 20), false)
  })
})

describe('SwipeEdgeIndicator', () => {
  it('renders ready detent scale/attribute and removes transform offsets under reduced motion', () => {
    const sel = '[data-slot="swipe-edge-indicator"]'
    const { rerender } = renderUi(h(SwipeEdgeIndicator, { swipe: { direction: 'back', progress: 0.5, ready: false } }))
    const el = document.querySelector<HTMLElement>(sel)
    assert.ok(el)
    assert.equal(el.dataset.direction, 'back')
    assert.equal(el.dataset.ready, undefined)
    assert.ok(el.style.transform.includes('translate3d(-7px, -50%, 0)'))

    rerender(h(SwipeEdgeIndicator, { swipe: { direction: 'back', progress: 1, ready: true } }))
    const ready = document.querySelector<HTMLElement>(sel)
    assert.ok(ready)
    assert.equal(ready.dataset.ready, 'true')
    assert.ok(ready.style.transform.includes('scale(1.06)'))

    document.documentElement.dataset.motion = 'reduce'
    rerender(h(SwipeEdgeIndicator, { swipe: { direction: 'forward', progress: 1, ready: true } }))
    const reduced = document.querySelector<HTMLElement>(sel)
    assert.ok(reduced)
    assert.equal(reduced.dataset.direction, 'forward')
    assert.equal(reduced.dataset.ready, 'true')
    assert.equal(reduced.style.transform, 'translate3d(0px, -50%, 0)')
  })
})
