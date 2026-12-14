/* A profile's machine as its buttons show it: the state from the shared list,
   the click in flight (`machine-flow`), and start/stop through the core.
   Per-profile `pending` and `restarting` flags live in a shared module store so
   `ProfileTopBar` and `ProfilePage`/`ProfileHeader` stay synchronously in sync
   (e.g. clicking «Restart now» in a banner immediately shows «Restarting» in
   the top bar). */
import { useCallback, useEffect, useSyncExternalStore } from 'react'

import { api, type ProfileState } from '~/shared/api'
import { useProfileState } from '~/shared/profiles-store'
import { confirmStartResources } from '~/shared/start-resources'
import { showError } from '~/shared/ui/error-toast'

import { machineView, press, settle, type MachineView, type Pending } from './machine-flow'

type LocalMachineState = { pending: Pending; restarting: boolean }

const IDLE: LocalMachineState = { pending: null, restarting: false }
const localByProfile = new Map<string, LocalMachineState>()
const listeners = new Set<() => void>()

function subscribe(listener: () => void): () => void {
  listeners.add(listener)
  return () => { listeners.delete(listener) }
}

function getLocal(id: string): LocalMachineState {
  return localByProfile.get(id) ?? IDLE
}

function setLocal(id: string, patch: Partial<LocalMachineState>): void {
  const cur = getLocal(id)
  const next: LocalMachineState = { ...cur, ...patch }
  if (next.pending === cur.pending && next.restarting === cur.restarting) return
  if (next.pending === null && !next.restarting) localByProfile.delete(id)
  else localByProfile.set(id, next)
  for (const listener of listeners) listener()
}

export function useMachine(id: string, fallback: ProfileState = 'stopped'): {
  view: MachineView
  act: () => void
  /** Restarts the machine, without asking: the ending guard asks first. */
  restart: () => void
} {
  const state = useProfileState(id) ?? fallback
  const local = useSyncExternalStore(subscribe, () => getLocal(id))
  const settledPending = local.pending && settle(state, local.pending) !== null ? local.pending : null

  useEffect(() => {
    if (local.pending && settle(state, local.pending) === null) {
      setLocal(id, { pending: null })
    }
  }, [id, state, local.pending])

  useEffect(() => api.onMachineError(e => {
    if (e.id === id) setLocal(id, { pending: null, restarting: false })
  }), [id])

  const act = useCallback(() => {
    const cur = getLocal(id)
    const activePending = cur.pending && settle(state, cur.pending) !== null ? cur.pending : null
    const next = press(state, activePending)
    if (!next || next === activePending) return
    setLocal(id, { pending: next })
    const run = next.action === 'start'
      ? confirmStartResources(id).then(proceed => {
        if (!proceed) {
          setLocal(id, { pending: null })
          return
        }
        return api.startMachine(id)
      })
      : api.stopMachine(id)
    run.catch((e: unknown) => {
      setLocal(id, { pending: null })
      showError(e)
    })
  }, [id, state])

  const restart = useCallback(() => {
    if (getLocal(id).restarting) return
    setLocal(id, { restarting: true })
    api.restartMachine(id).catch(showError).finally(() => setLocal(id, { restarting: false }))
  }, [id])

  return { view: machineView(state, settledPending, local.restarting), act, restart }
}
