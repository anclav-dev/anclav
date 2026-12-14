/* What a field shows after it was filled for the person (a pasted proxy line, a
   scanned code): a check mark that draws itself over a faint success tint, held
   a moment and then faded; or, if the fill failed, a short shake. The caller
   keeps the error text where it already shows it.

     const feedback = useFieldFeedback()
     <FieldFeedback state={feedback.state} doneLabel="Line read"><Input … /></FieldFeedback>
     feedback.done() / feedback.failed()

   Motion follows docs/DESIGN.md §11: the check draws in 400 ms
   (`animate-check-draw`), the tint comes and goes at `duration-popup`, the shake
   is `animate-shake`; with reduced motion the check is drawn at once and the
   shake is dropped. */
import { type ReactNode, useCallback, useEffect, useRef, useState } from 'react'

import { cn } from '~/shared/lib/cn'

export type FeedbackState = 'idle' | 'done' | 'fading' | 'failed'

/** How long the finished mark stays before it fades, and how long the shake lasts. */
const HOLD_MS = 1200
const FADE_MS = 200
const SHAKE_MS = 300

export function useFieldFeedback() {
  const [state, setState] = useState<FeedbackState>('idle')
  const timers = useRef<number[]>([])
  const stop = useCallback(() => {
    timers.current.forEach(id => window.clearTimeout(id))
    timers.current = []
  }, [])
  useEffect(() => stop, [stop])

  const run = useCallback((first: FeedbackState, steps: [FeedbackState, number][]) => {
    stop()
    setState(first)
    let at = 0
    for (const [next, after] of steps) {
      at += after
      timers.current.push(window.setTimeout(() => setState(next), at))
    }
  }, [stop])
  const done = useCallback(() => run('done', [['fading', HOLD_MS], ['idle', FADE_MS]]), [run])
  const failed = useCallback(() => run('failed', [['idle', SHAKE_MS]]), [run])
  return { state, done, failed }
}

export function FieldFeedback({ state, doneLabel, className, children }: {
  state: FeedbackState
  /** Read out by a screen reader when the fill worked. */
  doneLabel: string
  className?: string
  /** The field. */
  children: ReactNode
}) {
  const marked = state === 'done' || state === 'fading'
  return (
    <span className={cn('relative inline-flex', state === 'failed' && 'animate-shake motion-reduce:animate-none', className)}>
      {children}
      <span aria-hidden data-state={state}
        className={cn('pointer-events-none absolute inset-0 flex items-center justify-end rounded-md border border-success/32 bg-success/16 pe-2 text-success opacity-0 transition-opacity duration-popup ease-out', state === 'done' && 'opacity-100')}>
        {marked ? (
          <svg viewBox="0 0 16 16" className="size-4" fill="none" stroke="currentColor" strokeWidth={2}
            strokeLinecap="round" strokeLinejoin="round">
            <path d="M3 8.5 6.5 12 13 4.5" pathLength={1} strokeDasharray={1} strokeDashoffset={0}
              className="animate-check-draw motion-reduce:animate-none" />
          </svg>
        ) : null}
      </span>
      <span role="status" className="sr-only">{state === 'done' ? doneLabel : ''}</span>
    </span>
  )
}
