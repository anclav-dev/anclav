/* Shared reactive store of locally staged browser session transfers
   (`pending-transfers/`), kept current by `transfer:list-changed` events. */
import { useSyncExternalStore } from 'react'

import { api, type PendingTransferSummary } from '~/shared/api'

let current: PendingTransferSummary[] = []
let started = false
const listeners = new Set<() => void>()

function publish(next: PendingTransferSummary[]) {
  current = next
  for (const listener of listeners) listener()
}

export function refreshPendingTransfers(): Promise<PendingTransferSummary[]> {
  return api.listPendingTransfers().then(items => {
    publish(items)
    return items
  }, () => current)
}

function subscribe(listener: () => void): () => void {
  if (!started) {
    started = true
    void refreshPendingTransfers()
    api.onPendingTransfersChanged(items => {
      publish(items)
    })
  }
  listeners.add(listener)
  return () => { listeners.delete(listener) }
}

function getSnapshot(): PendingTransferSummary[] {
  return current
}

export function usePendingTransfers(): PendingTransferSummary[] {
  return useSyncExternalStore(subscribe, getSnapshot, getSnapshot)
}
