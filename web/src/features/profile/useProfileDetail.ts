/* A profile's details, kept current: loaded when the page opens (a skeleton
   until then), loaded again quietly when its machine's state changes (the old
   details stay on screen meanwhile), and replaced by what a change returned. */
import { useCallback, useEffect, useState } from 'react'

import { api, errorKind, errorMessage, type ProfileDetail } from '~/shared/api'
import { useProfileState } from '~/shared/profiles-store'

type Result = { id: string; detail: ProfileDetail } | { id: string; error: string; gone: boolean }

export function useProfileDetail(id: string) {
  const listed = useProfileState(id)
  const [result, setResult] = useState<Result | null>(null)
  const [attempt, setAttempt] = useState(0)

  useEffect(() => {
    let current = true
    api.getProfile(id).then(
      detail => { if (current) setResult({ id, detail }) },
      (e: unknown) => { if (current) setResult({ id, error: errorMessage(e), gone: errorKind(e) === 'notFound' }) },
    )
    return () => { current = false }
  }, [id, listed, attempt])

  const shown = result?.id === id ? result : null
  const reload = useCallback(() => {
    setResult(null)
    setAttempt(n => n + 1)
  }, [])
  const replace = useCallback((detail: ProfileDetail) => setResult({ id: detail.id, detail }), [])
  return {
    detail: shown && 'detail' in shown ? shown.detail : null,
    error: shown && 'error' in shown ? shown.error : null,
    /** The profile is not there any more (deleted elsewhere). */
    gone: shown !== null && 'gone' in shown && shown.gone,
    reload,
    replace,
  }
}
