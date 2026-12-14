/* The running machine's processes while the «Processes» section is shown and
   the window is seen: a watch is opened then and closed the moment either
   ends (the machine reads nothing without one). The last minute of the
   machine's CPU and memory is kept for the charts, from the watch's start
   only: a gap is never drawn over. */
import { useEffect, useState } from 'react'

import { api, type ProcessSample } from '~/shared/api'
import type { LivePoint } from '~/shared/ui/live-area'

import { machineCpuShare } from './process-table'

/** A minute of samples, one a second. */
export const HISTORY = 60

export type Processes = {
  /** None until the first sample comes. */
  sample: ProcessSample | null
  /** The machine's share of its processor (0..1). */
  cpu: LivePoint[]
  /** The memory in use, in bytes. */
  memory: LivePoint[]
  /** The watch could not open (the machine stopped meanwhile, or is too old). */
  error: unknown
}

const EMPTY: Processes = { sample: null, cpu: [], memory: [], error: null }

/** `history` with `point` at its end, a minute long at most. */
export function pushPoint(history: LivePoint[], point: LivePoint): LivePoint[] {
  const next = history.length >= HISTORY ? history.slice(history.length - HISTORY + 1) : history.slice()
  next.push(point)
  return next
}

function useVisible(): boolean {
  const [visible, setVisible] = useState(() => !document.hidden)
  useEffect(() => {
    const on = () => setVisible(!document.hidden)
    document.addEventListener('visibilitychange', on)
    return () => document.removeEventListener('visibilitychange', on)
  }, [])
  return visible
}

export function useProcesses(id: string, running: boolean): Processes {
  const visible = useVisible()
  const [state, setState] = useState<Processes>(EMPTY)
  const watching = running && visible
  useEffect(() => {
    if (!watching) return
    let live = true
    let seq = 0
    let close: (() => Promise<void>) | null = null
    api.watchProcesses(id, e => {
      if (!live) return
      if (e.kind === 'ended') return
      seq += 1
      const s = e.sample
      setState(prev => ({
        sample: s,
        cpu: pushPoint(prev.cpu, { seq, value: machineCpuShare(s) }),
        memory: pushPoint(prev.memory, { seq, value: s.memoryUsed }),
        error: null,
      }))
    }).then(w => {
      if (live) close = w.close
      else void w.close()
    }, (error: unknown) => { if (live) setState({ ...EMPTY, error }) })
    return () => {
      live = false
      void close?.()
      // The next watch starts from nothing: no stale numbers, no gap drawn over.
      setState(EMPTY)
    }
  }, [id, watching])
  return watching ? state : EMPTY
}
