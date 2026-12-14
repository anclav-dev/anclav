/* A profile's newest events (ADR 0026), read again whenever the core says
   they changed — never on a timer. Asks that come during a read make one more
   read after it, not one each. */
import { useEffect, useState } from 'react'

import { api, errorMessage, type MachineEventRow } from '~/shared/api'

/** No rows yet, so no time to show them against. */
const EPOCH = new Date(0)

/** `now`: when the rows came, for the times they show («yesterday» moves with it). */
type Read = { key: string; rows: MachineEventRow[]; now: Date } | { key: string; error: string }

export function useMachineEvents(id: string, limit: number): { rows: MachineEventRow[] | null; now: Date; error: string | null } {
  const key = `${id}:${limit}`
  const [read, setRead] = useState<Read | null>(null)
  useEffect(() => {
    let live = true
    let reading = false
    let again = false
    const once = () => {
      if (reading) {
        again = true
        return
      }
      reading = true
      api.machineEvents(id, limit)
        .then(rows => { if (live) setRead({ key, rows, now: new Date() }) },
          (e: unknown) => { if (live) setRead({ key, error: errorMessage(e) }) })
        .finally(() => {
          reading = false
          if (again && live) {
            again = false
            once()
          }
        })
    }
    once()
    const stop = api.onMachineEvents(changed => { if (changed === id) once() })
    return () => {
      live = false
      stop()
    }
  }, [id, limit, key])
  const shown = read?.key === key ? read : null
  return {
    rows: shown && 'rows' in shown ? shown.rows : null,
    now: shown && 'now' in shown ? shown.now : EPOCH,
    error: shown && 'error' in shown ? shown.error : null,
  }
}
