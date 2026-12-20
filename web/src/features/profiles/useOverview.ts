/* The Overview's data while it is shown: asked once, again when the profiles
   change (a machine writes its days at once when use starts or ends, and at
   most once a minute while traffic flows, which the core hears as a change)
   and when the window is seen again — at most every two seconds, the usage
   meter's pace, and never while the window is hidden. The clock moves on once a
   minute while it is seen, so an open stretch of use keeps counting. */
import { useEffect, useState } from 'react'

import { api, type Overview } from '~/shared/api'
import { onWinEngineBecameRunnable } from '~/shared/win-engine-store'

import { WEEK, dayNumber } from './overview-stats'

const AT_MOST_MS = 2000
const TICK_MS = 60_000
const MS_PER_S = 1000

export type OverviewState =
  | { status: 'loading' }
  | { status: 'error'; message: string }
  | { status: 'ready'; value: Overview }

export function useOverview(): { state: OverviewState; today: number; now: number; reload: () => void } {
  const [state, setState] = useState<OverviewState>({ status: 'loading' })
  const [now, setNow] = useState(() => Date.now())
  const [attempt, setAttempt] = useState(0)
  const today = dayNumber(new Date(now))

  useEffect(() => {
    let live = true
    let asking = false
    let again = false
    let last = 0
    let timer: ReturnType<typeof setTimeout> | null = null
    const read = () => {
      timer = null
      if (document.hidden) return
      if (asking) {
        again = true
        return
      }
      const wait = last + AT_MOST_MS - Date.now()
      if (wait > 0) {
        timer ??= setTimeout(read, wait)
        return
      }
      asking = true
      last = Date.now()
      api.overview(dayNumber(new Date()) - WEEK + 1).then(
        value => { if (live) setState({ status: 'ready', value }) },
        (e: unknown) => { if (live) setState(s => (s.status === 'ready' ? s : { status: 'error', message: e instanceof Error ? e.message : String(e) })) },
      ).finally(() => {
        asking = false
        if (again && live) {
          again = false
          read()
        }
      })
    }
    let tick: ReturnType<typeof setInterval> | null = null
    const startTick = () => {
      if (tick === null && !document.hidden) tick = setInterval(() => setNow(Date.now()), TICK_MS)
    }
    const stopTick = () => {
      if (tick !== null) {
        clearInterval(tick)
        tick = null
      }
    }
    const soon = () => { if (timer === null) read() }
    read()
    startTick()
    const stopProfiles = api.onProfiles(soon)
    const stopWinEngine = onWinEngineBecameRunnable(() => {
      last = 0
      if (timer !== null) {
        clearTimeout(timer)
        timer = null
      }
      setState(s => (s.status === 'error' ? { status: 'loading' } : s))
      read()
    })
    const onVisibility = () => {
      if (document.hidden) {
        stopTick()
        if (timer !== null) {
          clearTimeout(timer)
          timer = null
        }
        return
      }
      setNow(Date.now())
      startTick()
      soon()
    }
    document.addEventListener('visibilitychange', onVisibility)
    return () => {
      live = false
      stopProfiles()
      stopWinEngine()
      stopTick()
      if (timer !== null) clearTimeout(timer)
      document.removeEventListener('visibilitychange', onVisibility)
    }
  }, [attempt])

  return {
    state,
    today,
    now: now / MS_PER_S,
    reload: () => {
      setState({ status: 'loading' })
      setAttempt(n => n + 1)
    },
  }
}
