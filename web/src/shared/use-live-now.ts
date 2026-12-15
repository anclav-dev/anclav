/* Visibility-aware local clock hook for live idle countdowns (ADR 0033).
   Pauses `setInterval` whenever `document.hidden` is true, and refreshes
   `Date.now()` immediately and resumes on `visibilitychange` when visible. */
import { useEffect, useState } from 'react'

export function useLiveNow(intervalMs: number | null): number {
  const [nowMs, setNowMs] = useState(() => Date.now())

  useEffect(() => {
    if (intervalMs === null) return
    let timer: number | null = null
    let sync: number | null = null

    const stop = () => {
      if (sync !== null) {
        window.clearTimeout(sync)
        sync = null
      }
      if (timer !== null) {
        window.clearInterval(timer)
        timer = null
      }
    }

    const start = () => {
      if (timer !== null || document.hidden) return
      timer = window.setInterval(() => setNowMs(Date.now()), intervalMs)
    }

    const onVisibility = () => {
      if (document.hidden) {
        stop()
      } else {
        setNowMs(Date.now())
        start()
      }
    }

    if (!document.hidden) {
      sync = window.setTimeout(() => {
        sync = null
        setNowMs(Date.now())
      }, 0)
      start()
    }
    document.addEventListener('visibilitychange', onVisibility)
    return () => {
      stop()
      document.removeEventListener('visibilitychange', onVisibility)
    }
  }, [intervalMs])

  return nowMs
}
