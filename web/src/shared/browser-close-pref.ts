/* Preference for the Browser toolbar's Close button (`ask` | `close` | `hide`),
   persisted in `STORAGE_KEYS.browserCloseBehavior` and synchronized across both
   the main window (`BrowserWorkspace`) and standalone `browser.html` windows
   (`BrowserWindow`) via `window` `storage` events. */
import { useCallback, useSyncExternalStore } from 'react'

import { STORAGE_KEYS, readStored, storageArea, writeStored, type StorageLike } from './storage'

export type BrowserCloseBehavior = 'ask' | 'close' | 'hide'

export const DEFAULT_BROWSER_CLOSE_BEHAVIOR: BrowserCloseBehavior = 'ask'

const VALID: ReadonlySet<string> = new Set<BrowserCloseBehavior>(['ask', 'close', 'hide'])

const listeners = new Set<() => void>()

function normalize(raw: string | null): BrowserCloseBehavior {
  return raw !== null && VALID.has(raw) ? (raw as BrowserCloseBehavior) : DEFAULT_BROWSER_CLOSE_BEHAVIOR
}

function notify() {
  for (const fn of listeners) fn()
}

export function readBrowserCloseBehavior(
  store: StorageLike | null = storageArea(STORAGE_KEYS.browserCloseBehavior.area),
): BrowserCloseBehavior {
  return normalize(readStored(STORAGE_KEYS.browserCloseBehavior, store))
}

export function writeBrowserCloseBehavior(
  next: BrowserCloseBehavior,
  store: StorageLike | null = storageArea(STORAGE_KEYS.browserCloseBehavior.area),
): void {
  writeStored(STORAGE_KEYS.browserCloseBehavior, next, store)
  notify()
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener)
  if (typeof window === 'undefined') {
    return () => { listeners.delete(listener) }
  }
  const onStorage = (e: StorageEvent) => {
    if (e.key === null || e.key === STORAGE_KEYS.browserCloseBehavior.name) {
      listener()
    }
  }
  window.addEventListener('storage', onStorage)
  return () => {
    listeners.delete(listener)
    window.removeEventListener('storage', onStorage)
  }
}

export function useBrowserCloseBehavior(): [BrowserCloseBehavior, (next: BrowserCloseBehavior) => void] {
  const value = useSyncExternalStore(subscribe, () => readBrowserCloseBehavior(), () => DEFAULT_BROWSER_CLOSE_BEHAVIOR)
  const update = useCallback((next: BrowserCloseBehavior) => {
    writeBrowserCloseBehavior(next)
  }, [])
  return [value, update]
}
