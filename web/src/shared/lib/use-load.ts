/* Loading something from the core with a visible state: loading (a skeleton or a
   spinner, never blank), ready, or the error with a way to try again. The state
   is tied to what was asked for (`key` and the attempt), so asking for something
   else shows loading at once, without a stale value in between. */
import { useCallback, useEffect, useRef, useState } from 'react'

export type Load<T> = { status: 'loading' } | { status: 'ready'; value: T } | { status: 'error'; message: string }

type Settled<T> = { ask: string; result: Load<T> }

export function useLoad<T>(load: () => Promise<T>, key: string): { state: Load<T>; reload: () => void } {
  const [attempt, setAttempt] = useState(0)
  const [settled, setSettled] = useState<Settled<T> | null>(null)
  // The latest loader, so the effect runs only when `key` or the attempt changes.
  const loader = useRef(load)
  useEffect(() => {
    loader.current = load
  })
  const ask = `${key}#${attempt}`

  useEffect(() => {
    let current = true
    loader.current().then(
      value => {
        if (current) setSettled({ ask, result: { status: 'ready', value } })
      },
      (error: unknown) => {
        const message = error instanceof Error ? error.message : String(error)
        if (current) setSettled({ ask, result: { status: 'error', message } })
      },
    )
    return () => {
      current = false
    }
  }, [ask])

  const reload = useCallback(() => setAttempt(n => n + 1), [])
  const state: Load<T> = settled?.ask === ask ? settled.result : { status: 'loading' }
  return { state, reload }
}
