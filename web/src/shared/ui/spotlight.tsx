/* Jump & Spotlight primitive (`shared/lib/spotlight.ts`): scrolls the target
   into view and applies a brief neutral gray highlight (`data-spotlight="active"`).
   StrictMode-safe: separates one-shot consumption from scroll/timer scheduling,
   respects OS and in-app reduced motion, and replays cleanly in WKWebView. */
import { type ReactNode, useEffect, useRef, useState } from 'react'

import { cn } from '~/shared/lib/cn'
import { SPOTLIGHT_DURATION_MS, consumeSpotlight, subscribeSpotlight, type SpotlightTarget } from '~/shared/lib/spotlight'

export type SpotlightVariant = 'card' | 'row'

type ActiveRun = { target: SpotlightTarget; seq: number }

function prefersReducedMotion(): boolean {
  if (typeof document !== 'undefined' && document.documentElement.dataset.motion === 'reduce') return true
  return typeof window !== 'undefined'
    && typeof window.matchMedia === 'function'
    && window.matchMedia('(prefers-reduced-motion: reduce)').matches
}

function scheduleFrame(cb: () => void): () => void {
  if (typeof requestAnimationFrame === 'function') {
    const id = requestAnimationFrame(() => cb())
    return () => { if (typeof cancelAnimationFrame === 'function') cancelAnimationFrame(id) }
  }
  const id = setTimeout(cb, 0)
  return () => clearTimeout(id)
}

function scrollTargetIntoView(el: HTMLElement | null): void {
  if (!el || typeof el.scrollIntoView !== 'function') return
  el.scrollIntoView({ behavior: prefersReducedMotion() ? 'auto' : 'smooth', block: 'center' })
}

/** Claims pending spotlight requests for `target` once `ready`, scrolls the bound
 *  element into view, and reports whether the highlight is currently active. */
export function useSpotlight<T extends HTMLElement = HTMLDivElement>(target: SpotlightTarget, ready = true) {
  const ref = useRef<T>(null)
  const [run, setRun] = useState<ActiveRun | null>(null)
  const [shownSeq, setShownSeq] = useState<number | null>(null)
  const shownSeqRef = useRef<number | null>(null)
  const runSeq = run?.target === target ? run.seq : null

  useEffect(() => {
    if (!ready) return
    const claim = () => {
      const seq = consumeSpotlight(target)
      if (seq !== null) setRun({ target, seq })
    }
    claim()
    return subscribeSpotlight(claim)
  }, [target, ready])

  useEffect(() => {
    if (runSeq === null) {
      if (shownSeqRef.current !== null) {
        shownSeqRef.current = null
        setShownSeq(null)
      }
      return
    }
    let cancelFrame: (() => void) | null = null
    let timerId: ReturnType<typeof setTimeout> | null = null
    const startTimer = () => {
      timerId = setTimeout(() => {
        timerId = null
        shownSeqRef.current = null
        setShownSeq(null)
        setRun(cur => (cur?.seq === runSeq ? null : cur))
      }, SPOTLIGHT_DURATION_MS)
    }
    const replaying = shownSeqRef.current !== null && shownSeqRef.current !== runSeq
    if (replaying) {
      // Wait two frames with `data-spotlight` absent so WKWebView restarts keyframes cleanly.
      cancelFrame = scheduleFrame(() => {
        cancelFrame = scheduleFrame(() => {
          cancelFrame = null
          void ref.current?.offsetWidth
          shownSeqRef.current = runSeq
          setShownSeq(runSeq)
          scrollTargetIntoView(ref.current)
          startTimer()
        })
      })
    } else {
      shownSeqRef.current = runSeq
      setShownSeq(runSeq)
      cancelFrame = scheduleFrame(() => { cancelFrame = null; scrollTargetIntoView(ref.current) })
      startTimer()
    }
    return () => {
      cancelFrame?.()
      if (timerId !== null) clearTimeout(timerId)
    }
  }, [runSeq])

  return { ref, active: runSeq !== null && shownSeq === runSeq }
}

/** Wraps a card (`variant="card"`) or row (`variant="row"`) so cross-section
 *  jumps scroll to it and apply a subtle neutral gray spotlight highlight. */
export function Spotlight({ target, variant = 'card', ready = true, className, children }: {
  target: SpotlightTarget
  variant?: SpotlightVariant
  /** Defer claiming and scrolling until surrounding async layout settles. */
  ready?: boolean
  className?: string
  children: ReactNode
}) {
  const { ref, active } = useSpotlight<HTMLDivElement>(target, ready)
  return (
    <div
      ref={ref}
      data-slot="spotlight"
      data-spotlight-target={target}
      data-spotlight-variant={variant}
      data-spotlight={active ? 'active' : undefined}
      className={cn(
        'relative',
        variant === 'row'
          ? 'first:rounded-t-lg last:rounded-b-lg [&>[data-slot=settings-row]]:rounded-none'
          : 'rounded-lg',
        className,
      )}
    >
      {children}
    </div>
  )
}
