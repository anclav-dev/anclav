/* Lightweight pub/sub notifying profile vault summaries (`ControlHubModules`)
   whenever a profile's vault entries change. */

const listeners = new Set<(profileId: string) => void>()

export function notifyVaultChanged(profileId: string): void {
  for (const listener of listeners) listener(profileId)
}

export function subscribeVaultChanged(profileId: string, listener: () => void): () => void {
  const wrapped = (changedId: string) => {
    if (changedId === profileId) listener()
  }
  listeners.add(wrapped)
  return () => { listeners.delete(wrapped) }
}
