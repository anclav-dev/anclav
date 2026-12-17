/* The machine's `~/work` folders no project syncs (ADR 0006), kept current
   while the profile's page shows them: loaded when the machine runs, again
   when the window comes back to the front (an agent may have made one), and
   after a save. None while the machine is stopped. */
import { useEffect, useState } from 'react'

import { api, type MachineFolder } from '~/shared/api'
import { useLoad } from '~/shared/lib/use-load'

export function useMachineFolders(profileId: string, running: boolean) {
  const key = `${profileId}:${String(running)}`
  const { state, reload } = useLoad<MachineFolder[]>(
    () => (running ? api.machineFolders(profileId) : Promise.resolve([])),
    key,
  )
  // The last list stays while a reload runs, so the rows do not blink.
  const [kept, setKept] = useState<{ key: string; value: MachineFolder[] } | null>(null)
  if (state.status === 'ready' && (kept?.key !== key || kept.value !== state.value)) setKept({ key, value: state.value })
  useEffect(() => {
    if (!running) return undefined
    const onFocus = () => reload()
    window.addEventListener('focus', onFocus)
    return () => window.removeEventListener('focus', onFocus)
  }, [running, reload])
  return { folders: kept?.key === key ? kept.value : [], reload }
}
