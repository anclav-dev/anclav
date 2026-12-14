/* «Unlock» asked from anywhere (a failure's message, Settings → Secrets): the
   one unlock dialog (`features/settings`, mounted by the app) hears it, unlocks
   the store and then runs what failed again, when it was given. */
import type { StoreKind } from './api-types-secrets'
import { CoreError } from './core-errors'
import { t } from './i18n'

export type UnlockAsk = { kind: StoreKind; retry?: () => void }

const listeners = new Set<(ask: UnlockAsk) => void>()

export function askUnlock(ask: UnlockAsk) {
  for (const l of listeners) l(ask)
}

export function onUnlockAsked(listener: (ask: UnlockAsk) => void): () => void {
  listeners.add(listener)
  return () => { listeners.delete(listener) }
}

/** A failure's message button for a secret store's failure: «Unlock» when it is
 *  locked, «Retry» for the others when what failed can run again. */
export function storeAction(error: unknown, retry?: () => void): { label: string; onClick: () => void } | undefined {
  if (!(error instanceof CoreError) || !error.code.startsWith('store')) return undefined
  if (error.kind === 'locked') {
    const kind = error.params.store as StoreKind
    return { label: t('Unlock'), onClick: () => askUnlock({ kind, retry }) }
  }
  return retry ? { label: t('Retry'), onClick: retry } : undefined
}
