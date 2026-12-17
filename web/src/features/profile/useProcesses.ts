/* The running machine's processes while the «Processes» section (or the
   profile's process window) is shown and the window is seen: a watch is
   opened then, with the views shown, and closed the moment either ends (the
   machine reads nothing without one). Another view is another watch; what
   came is kept across it. The samples' own processor and memory shares are
   kept too, as the charts' points where the app keeps no history of the
   machine (a Direct VPS), from the first watch's start only. */
import { useEffect, useState } from 'react'

import { api, type ProcessDetail, type ProcessSample } from '~/shared/api'
import { usePageVisible } from '~/shared/hooks/usePageVisible'
import { CHART_SPAN_MS, type TimePoint } from '~/shared/time-chart-model'

import { machineCpuShare, memoryShare } from './process-table'

export type Processes = {
  /** None until the first sample comes. */
  sample: ProcessSample | null
  /** The machine's share of its processor and of its memory, as they came. */
  cpu: TimePoint[]
  memory: TimePoint[]
  /** When the last sample came (ms since 1970). */
  at: number
  /** The watch could not open (the machine stopped meanwhile, or is too old). */
  error: unknown
}

const EMPTY: Processes = { sample: null, cpu: [], memory: [], at: 0, error: null }

/** `points` with `point` at their end, only as far back as a chart shows. */
export function pushPoint(points: readonly TimePoint[], point: TimePoint): TimePoint[] {
  const since = point.at - CHART_SPAN_MS
  return [...points.filter(p => p.at > since), point]
}

export function useProcesses(id: string, running: boolean, details: readonly ProcessDetail[]): Processes {
  const visible = usePageVisible()
  const [state, setState] = useState<Processes>(EMPTY)
  const watching = running && visible
  const views = details.join(',')
  // Another machine, or a watch begun anew, starts from nothing: no stale
  // numbers, no gap drawn over. Another view keeps what came.
  const run = `${id}:${watching}`
  const [shownRun, setShownRun] = useState(run)
  if (shownRun !== run) {
    setShownRun(run)
    setState(EMPTY)
  }
  useEffect(() => {
    if (!watching) return
    let live = true
    let close: (() => Promise<void>) | null = null
    const asked = views ? (views.split(',') as ProcessDetail[]) : []
    api.watchProcesses(id, asked, e => {
      if (!live || e.kind === 'ended') return
      const s = e.sample
      const at = Date.now()
      setState(prev => ({
        sample: s,
        cpu: pushPoint(prev.cpu, { at, value: machineCpuShare(s) }),
        memory: pushPoint(prev.memory, { at, value: memoryShare(s) }),
        at,
        error: null,
      }))
    }).then(w => {
      if (live) close = w.close
      else void w.close()
    }, (error: unknown) => { if (live) setState({ ...EMPTY, error }) })
    return () => {
      live = false
      void close?.()
    }
  }, [id, watching, views])
  return watching ? state : EMPTY
}
