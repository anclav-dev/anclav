/* Pre-start host RAM & disk space check: asks the mounted `StartResourceHost`
   dialog to confirm when starting a local VM would tighten memory or disk on
   this computer. Never blocks power users who click «Start anyway». */
import { api, type ResourceWarning } from './api'

export type StartResourceAsk = {
  profileId: string
  warnings: ResourceWarning[]
  resolve: (proceed: boolean) => void
}

const listeners = new Set<(ask: StartResourceAsk) => void>()

export function onStartResourceAsked(listener: (ask: StartResourceAsk) => void): () => void {
  listeners.add(listener)
  return () => { listeners.delete(listener) }
}

/** Checks host RAM/disk before starting `profileId`. Returns `true` to start,
 *  `false` if the user cancelled the warning dialog. Fails open if the check
 *  itself errors or no host dialog is mounted. */
export async function confirmStartResources(profileId: string): Promise<boolean> {
  if (listeners.size === 0) return true
  let check: { ok: boolean; warnings: ResourceWarning[] }
  try {
    check = await api.checkStartResources(profileId)
  } catch {
    return true
  }
  if (check.ok || check.warnings.length === 0) return true
  return new Promise<boolean>(resolve => {
    const ask: StartResourceAsk = { profileId, warnings: check.warnings, resolve }
    for (const listener of listeners) {
      listener(ask)
      break
    }
  })
}

/** Runs the pre-start resource check, then starts the machine when confirmed.
 *  Returns `true` if `startMachine` was invoked, `false` if cancelled. */
export async function startMachineWithCheck(id: string): Promise<boolean> {
  const ok = await confirmStartResources(id)
  if (!ok) return false
  await api.startMachine(id)
  return true
}
