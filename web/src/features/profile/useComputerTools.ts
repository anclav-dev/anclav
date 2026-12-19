/* State of the computer's tools for one profile (ADR 0038): what the computer
   has with this profile's choices, a change at a time (the tool or set being
   changed is busy), looking again, and the runs' journal, fetched again when
   an ask of this profile is answered. */
import { useCallback, useEffect, useRef, useState } from 'react'

import { api, errorMessage, type ComputerToolsStatus, type ToolAsk, type ToolRun } from '~/shared/api'
import { showError } from '~/shared/ui/error-toast'

type Loaded<T> = { kind: 'ready'; data: T } | { kind: 'error'; message: string } | { kind: 'loading' }

type ToolsState = {
  profileId: string
  status: Loaded<ComputerToolsStatus>
  busy: string | null
  scanning: boolean
}

type RunsState = {
  profileId: string
  runs: ToolRun[] | null
  error: string | null
}

export function useComputerTools(profileId: string) {
  const [state, setState] = useState<ToolsState>({
    profileId, status: { kind: 'loading' }, busy: null, scanning: false,
  })
  const seq = useRef(0)
  const busySeq = useRef(0)
  const scanSeq = useRef(0)
  const mounted = useRef(true)

  useEffect(() => {
    mounted.current = true
    return () => { mounted.current = false }
  }, [])

  const settle = useCallback((mine: number, targetId: string, next: Loaded<ComputerToolsStatus>) => {
    if (mounted.current && mine === seq.current) {
      setState(prev => ({
        profileId: targetId,
        status: next,
        busy: prev.profileId === targetId ? prev.busy : null,
        scanning: prev.profileId === targetId ? prev.scanning : false,
      }))
    }
  }, [])

  const load = useCallback(() => {
    const mine = ++seq.current
    api.computerTools(profileId).then(
      data => settle(mine, profileId, { kind: 'ready', data }),
      (e: unknown) => settle(mine, profileId, { kind: 'error', message: errorMessage(e) }),
    )
  }, [profileId, settle])

  useEffect(() => {
    load()
    return () => {
      seq.current += 1
      busySeq.current += 1
      scanSeq.current += 1
    }
  }, [load])
  useAnsweredAsks(profileId, load)

  const current = state.profileId === profileId
  const status: Loaded<ComputerToolsStatus> = current ? state.status : { kind: 'loading' }
  const busy = current ? state.busy : null
  const scanning = current ? state.scanning : false

  /** Applies an already-returned snapshot (e.g. from AddComputerToolDialog), bypassing busy lock. */
  const apply = useCallback((next: ComputerToolsStatus) => {
    const mine = ++seq.current
    settle(mine, profileId, { kind: 'ready', data: next })
  }, [profileId, settle])

  /** One change at a time; `key` names what shows as busy. */
  const change = (key: string, call: () => Promise<ComputerToolsStatus>) => {
    if (busy !== null) return
    const mine = ++seq.current
    const myBusy = ++busySeq.current
    setState(prev => ({
      profileId,
      status: prev.profileId === profileId ? prev.status : { kind: 'loading' },
      busy: key,
      scanning: prev.profileId === profileId ? prev.scanning : false,
    }))
    call().then(
      data => settle(mine, profileId, { kind: 'ready', data }),
      (e: unknown) => {
        if (!mounted.current || mine !== seq.current) return
        showError(e)
        load()
      },
    ).finally(() => {
      if (mounted.current && myBusy === busySeq.current) {
        setState(prev => (prev.profileId === profileId ? { ...prev, busy: null } : prev))
      }
    })
  }

  const rescan = () => {
    if (scanning) return
    const mine = ++seq.current
    const myScan = ++scanSeq.current
    setState(prev => ({
      profileId,
      status: prev.profileId === profileId ? prev.status : { kind: 'loading' },
      busy: prev.profileId === profileId ? prev.busy : null,
      scanning: true,
    }))
    api.rescanComputerTools(profileId).then(
      data => settle(mine, profileId, { kind: 'ready', data }),
      (e: unknown) => { if (mounted.current && mine === seq.current) showError(e) },
    ).finally(() => {
      if (mounted.current && myScan === scanSeq.current) {
        setState(prev => (prev.profileId === profileId ? { ...prev, scanning: false } : prev))
      }
    })
  }

  return { status, busy, scanning, apply, change, rescan, retry: load, profileId }
}

export function useToolRuns(profileId: string) {
  const [state, setState] = useState<RunsState>({ profileId, runs: null, error: null })
  const seq = useRef(0)
  const mounted = useRef(true)

  useEffect(() => {
    mounted.current = true
    return () => { mounted.current = false }
  }, [])

  const load = useCallback(() => {
    const mine = ++seq.current
    api.toolRuns(profileId).then(
      list => {
        if (mounted.current && mine === seq.current) {
          setState({ profileId, runs: list, error: null })
        }
      },
      (e: unknown) => {
        if (mounted.current && mine === seq.current) {
          setState(prev => ({
            profileId,
            runs: prev.profileId === profileId ? prev.runs : null,
            error: errorMessage(e),
          }))
        }
      },
    )
  }, [profileId])

  useEffect(() => {
    load()
    const stop = api.onMachineEvents(changed => {
      if (changed === profileId) load()
    })
    return () => {
      seq.current += 1
      stop()
    }
  }, [profileId, load])
  useAnsweredAsks(profileId, load)

  const current = state.profileId === profileId
  return {
    runs: current ? state.runs : null,
    error: current ? state.error : null,
    retry: load,
  }
}

/** Calls `onAnswered` when an ask of this profile goes away (answered, or
 *  waited out): a run in its journal, or a tool it enabled. Seeds from
 *  `api.toolAsks()` so asks pending before mount are tracked too. */
function useAnsweredAsks(profileId: string, onAnswered: () => void) {
  useEffect(() => {
    let live = true
    let sawPush = false
    let known = new Set<string>()
    const mineOf = (asks: readonly ToolAsk[]) =>
      new Set(asks.filter(a => a.profileId === profileId).map(a => a.id))

    const stop = api.onToolAsks(asks => {
      if (!live) return
      sawPush = true
      const mine = mineOf(asks)
      if ([...known].some(id => !mine.has(id))) onAnswered()
      known = mine
    })

    api.toolAsks().then(asks => {
      if (!live) return
      const initial = mineOf(asks)
      if (!sawPush) {
        known = initial
      } else if ([...initial].some(id => !known.has(id))) {
        onAnswered()
      }
    }, () => {
      // Live events still arrive through `onToolAsks`.
    })

    return () => {
      live = false
      stop()
    }
  }, [profileId, onAnswered])
}
