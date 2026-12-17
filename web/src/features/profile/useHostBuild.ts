/* State of «Computer bridge» (`HostBuildSection`, ADR 0030):
   the mode switch, the status (project scan + last build, fetched on mount, on
   project changes and after a «yes» or its take-back) and a light poll of the
   last build alone while the machine runs. */
import { useCallback, useEffect, useRef, useState } from 'react'

import {
  api,
  CoreError,
  errorMessage,
  type HostBuildLast,
  type HostBuildMode,
  type HostBuildProject,
  type HostBuildStatus,
  type ProfileDetail,
} from '~/shared/api'
import { showError } from '~/shared/ui/error-toast'

import { needsRescan, newerLastBuild } from './host-build-words'
import { useRestartAsk } from './useRestartAsk'

/** How often the last build is asked for while the machine runs. */
export const LAST_BUILD_POLL_MS = 10_000

type SettledStatus =
  | { kind: 'ready'; data: HostBuildStatus }
  | { kind: 'error'; message: string }

function useMounted() {
  const mountedRef = useRef(true)
  useEffect(() => {
    mountedRef.current = true
    return () => {
      mountedRef.current = false
    }
  }, [])
  return mountedRef
}

/** The mode switch. A running machine that takes the mode only when it starts
 *  again answers `restartNeeded` with nothing saved: the person is asked
 *  (`restartDialog`, the app's one «Restart the machine?») and on «Restart» the
 *  mode is saved and the machine restarts; «Cancel» keeps the old one. */
export function useHostBuildMode(profile: ProfileDetail, onChange: (p: ProfileDetail) => void) {
  const mode = profile.hostBuildMode
  const [toggling, setToggling] = useState(false)
  const mountedRef = useMounted()
  const restart = useRestartAsk<HostBuildMode>({ onRestart: nextMode => send(nextMode, true) })

  function send(nextMode: HostBuildMode, withRestart: boolean) {
    setToggling(true)
    api.setHostBuildMode(profile.id, nextMode, withRestart).then(
      next => {
        if (mountedRef.current) onChange(next)
      },
      (e: unknown) => {
        if (!mountedRef.current) return
        if (!withRestart && e instanceof CoreError && e.code === 'restartNeeded') restart.ask(nextMode)
        else showError(e)
      },
    ).finally(() => {
      if (mountedRef.current) setToggling(false)
    })
  }

  const setMode = (nextMode: HostBuildMode) => send(nextMode, false)

  return { mode, toggling, setMode, restartDialog: restart.dialog }
}

/** The status in Safe and Unrestricted modes, with «Allow» and its take-back. */
export function useHostBuildStatus(profile: ProfileDetail) {
  const mode = profile.hostBuildMode
  const on = mode !== 'off'
  const running = profile.state === 'running'
  const [settled, setSettled] = useState<SettledStatus | null>(null)
  const [busyProject, setBusyProject] = useState<string | null>(null)
  const [lastBuild, setLastBuild] = useState<HostBuildLast | null | undefined>(undefined)
  const [now, setNow] = useState(() => Date.now() / 1000)
  const lastRef = useRef<HostBuildLast | null | undefined>(undefined)
  const mountedRef = useMounted()
  const seqRef = useRef(0)

  const takeLast = useCallback((next: HostBuildLast | null) => {
    const shown = newerLastBuild(lastRef.current, next)
    lastRef.current = shown
    setLastBuild(shown)
  }, [])

  const applyFetched = useCallback((seq: number, result: SettledStatus) => {
    if (!mountedRef.current || seq !== seqRef.current) return
    setSettled(result)
    if (result.kind === 'ready') takeLast(result.data.lastBuild)
    setNow(Date.now() / 1000)
  }, [mountedRef, takeLast])

  const refresh = useCallback(() => {
    const seq = ++seqRef.current
    api.hostBuildStatus(profile.id).then(
      data => applyFetched(seq, { kind: 'ready', data }),
      (e: unknown) => applyFetched(seq, { kind: 'error', message: errorMessage(e) }),
    )
  }, [profile.id, applyFetched])

  useEffect(() => {
    if (mode === 'off') return
    refresh()
    return () => {
      seqRef.current += 1
    }
  }, [mode, refresh])

  useEffect(() => {
    if (mode !== 'restricted') return
    return api.onProjects(change => {
      if (change.id === profile.id) refresh()
    })
  }, [profile.id, mode, refresh])

  useEffect(() => {
    if (!on || !running) return
    const timer = setInterval(() => {
      api.hostBuildLast(profile.id).then(next => {
        if (!mountedRef.current) return
        if (mode === 'restricted' && needsRescan(lastRef.current, next)) refresh()
        takeLast(next)
        setNow(Date.now() / 1000)
      }, () => {
        // A missed poll keeps what is shown; the next one asks again.
      })
    }, LAST_BUILD_POLL_MS)
    return () => clearInterval(timer)
  }, [profile.id, on, running, mode, mountedRef, refresh, takeLast])

  const act = (project: HostBuildProject, call: () => Promise<HostBuildStatus>) => {
    const seq = ++seqRef.current
    setBusyProject(project.name)
    call().then(
      data => applyFetched(seq, { kind: 'ready', data }),
      (e: unknown) => {
        if (!mountedRef.current) return
        showError(e)
        refresh()
      },
    ).finally(() => {
      if (mountedRef.current) setBusyProject(null)
    })
  }
  const approve = (project: HostBuildProject) => {
    const digest = project.digest
    if (digest) act(project, () => api.approveHostBuild(profile.id, project.name, digest))
  }
  const revoke = (project: HostBuildProject) => act(project, () => api.revokeHostBuild(profile.id, project.name))

  // An answer for another mode (just switched) counts as not loaded yet.
  const ready = settled?.kind === 'ready' && settled.data.mode === mode ? settled.data : null
  const error = settled?.kind === 'error' ? settled.message : null
  return { ready, error, lastBuild, now, busyProject, refresh, approve, revoke }
}
