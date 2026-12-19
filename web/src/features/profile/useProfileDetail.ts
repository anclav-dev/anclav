/* A profile's details, kept current: loaded when the page opens (a skeleton
   until then), loaded again quietly when its machine reaches a stable state
   (skipping transient `starting`/`stopping` states so remote opens do not fire
   redundant SSH probes), and replaced by what a change returned. */
import { useCallback, useEffect, useRef, useState } from 'react'

import { api, errorKind, errorMessage, type ProfileDetail, type ProfileState } from '~/shared/api'
import { useProfileState } from '~/shared/profiles-store'

type Result = { id: string; detail: ProfileDetail } | { id: string; error: string; gone: boolean }
type StateEpoch = { id: string; listed: ProfileState | undefined; gen: number }

export function useProfileDetail(id: string) {
  const listed = useProfileState(id)
  const [result, setResult] = useState<Result | null>(null)
  const [attempt, setAttempt] = useState(0)
  const [epoch, setEpoch] = useState<StateEpoch>(() => ({ id, listed, gen: 0 }))
  const idRef = useRef(id)
  useEffect(() => { idRef.current = id }, [id])

  if (epoch.id !== id) {
    setEpoch({ id, listed, gen: 0 })
  } else if (epoch.listed !== listed) {
    const transitional = listed === 'starting' || listed === 'stopping'
    setEpoch({ id, listed, gen: transitional ? epoch.gen : epoch.gen + 1 })
  }

  useEffect(() => {
    let current = true
    api.getProfile(id).then(
      detail => { if (current) setResult({ id, detail }) },
      (e: unknown) => { if (current) setResult({ id, error: errorMessage(e), gone: errorKind(e) === 'notFound' }) },
    )
    return () => { current = false }
  }, [id, epoch.gen, attempt])

  const shown = result?.id === id ? result : null
  const reload = useCallback(() => {
    setResult(null)
    setAttempt(n => n + 1)
  }, [])
  const replace = useCallback((detail: ProfileDetail) => {
    if (detail.id === idRef.current) setResult({ id: detail.id, detail })
  }, [])
  return {
    detail: shown && 'detail' in shown ? shown.detail : null,
    error: shown && 'error' in shown ? shown.error : null,
    /** The profile is not there any more (deleted elsewhere). */
    gone: shown !== null && 'gone' in shown && shown.gone,
    reload,
    replace,
  }
}
