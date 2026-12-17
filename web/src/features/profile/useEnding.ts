/* Ending a process, the same on the profile's page and in its process
   window: asking first; a process still there a few seconds after it was
   asked to end is offered to be ended at once (`ProcessEnding.tsx` asks). */
import { useEffect, useState } from 'react'

import { api, type ProcessRow, type ProcessSample } from '~/shared/api'
import { t } from '~/shared/i18n'
import { showError } from '~/shared/ui/error-toast'

/** How long a process asked to end has before «End at once» is offered. */
const GRACE_MS = 3000

type Ending = { row: ProcessRow; stage: 'ask' | 'stuck' }

export type Endings = {
  ending: Ending | null
  ask: (row: ProcessRow) => void
  kill: (row: ProcessRow, force?: boolean) => void
  close: () => void
}

/** Asking a process to end, and offering to end it at once when it stays. */
export function useEnding(profileId: string, sample: ProcessSample | null): Endings {
  const [ending, setEnding] = useState<Ending | null>(null)
  const [waiting, setWaiting] = useState<{ row: ProcessRow; since: number } | null>(null)
  const alive = (row: ProcessRow) => sample?.processes.some(p => p.pid === row.pid && p.started === row.started) ?? false
  const stillThere = waiting !== null && alive(waiting.row)
  useEffect(() => {
    if (!waiting || !stillThere) return
    const left = Math.max(0, waiting.since + GRACE_MS - Date.now())
    const timer = setTimeout(() => {
      setWaiting(null)
      setEnding(e => e ?? { row: waiting.row, stage: 'stuck' })
    }, left)
    return () => clearTimeout(timer)
  }, [waiting, stillThere])
  const kill = (row: ProcessRow, force = true) => {
    setEnding(null)
    api.signalProcess(profileId, row.pid, row.started, force).then(outcome => {
      if (outcome === 'protected') showError(new Error(t('This process keeps the machine running and cannot be ended.')))
      else if (outcome === 'failed') showError(new Error(t('The process could not be ended.')))
      else if (outcome === 'sent' && !force) setWaiting({ row, since: Date.now() })
    }, showError)
  }
  return {
    ending,
    ask: (row: ProcessRow) => setEnding({ row, stage: 'ask' }),
    kill,
    close: () => setEnding(null),
  }
}
