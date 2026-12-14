/* Cached installed external apps + last-used direct-remote editor preference
   for `ProfileTopBar`'s 1-click «Open in <Editor> ▾» primary CTA. Caches by
   `api.listExternalApps` function identity so production fetches once while
   tests that stub `api.listExternalApps` automatically see fresh results. */
import { useEffect, useState } from 'react'

import { api, type ExternalAppView } from './api'
import { STORAGE_KEYS, readStored, removeStored, writeStored } from './storage'

let cachedFn: typeof api.listExternalApps | null = null
let cachedApps: ExternalAppView[] | null = null
let inflight: Promise<ExternalAppView[]> | null = null

const lastEditorListeners = new Set<() => void>()

export function readLastEditor(): string | null {
  const id = readStored(STORAGE_KEYS.lastExternalEditor)?.trim()
  return id || null
}

export function rememberLastEditor(appId: string): void {
  if (!appId.trim()) return
  writeStored(STORAGE_KEYS.lastExternalEditor, appId.trim())
  for (const listener of lastEditorListeners) listener()
}

export function clearLastEditor(): void {
  removeStored(STORAGE_KEYS.lastExternalEditor)
  for (const listener of lastEditorListeners) listener()
}

/** Picks the preferred installed external app (chosen default/last-used if
 *  installed, otherwise the first installed direct-remote editor, or `null`). */
export function pickPrimaryEditor(
  apps: readonly ExternalAppView[],
  lastUsedId: string | null = readLastEditor(),
): ExternalAppView | null {
  if (lastUsedId) {
    const preferred = apps.find(app => app.installed && app.id === lastUsedId)
    if (preferred) return preferred
  }
  const editors = apps.filter(app => app.installed && app.directRemote)
  return editors[0] ?? null
}

/** Returns installed external apps (cached per `api.listExternalApps` reference)
 *  and the current remembered editor id. */
export function useExternalAppsCatalog(): {
  apps: readonly ExternalAppView[]
  loaded: boolean
  lastEditorId: string | null
} {
  const fetchFn = api.listExternalApps
  const [state, setState] = useState<{ fn: typeof fetchFn; apps: ExternalAppView[] } | null>(() => (
    cachedFn === fetchFn && cachedApps ? { fn: fetchFn, apps: cachedApps } : null
  ))
  const [lastEditorId, setLastEditorId] = useState<string | null>(readLastEditor)

  useEffect(() => {
    const sync = () => setLastEditorId(readLastEditor())
    lastEditorListeners.add(sync)
    return () => { lastEditorListeners.delete(sync) }
  }, [])

  useEffect(() => {
    if (cachedFn === fetchFn && cachedApps) return
    let active = true
    if (cachedFn !== fetchFn) {
      cachedFn = fetchFn
      cachedApps = null
      inflight = fetchFn()
        .then(list => {
          if (cachedFn === fetchFn) cachedApps = list
          return list
        })
        .catch(() => {
          if (cachedFn === fetchFn) {
            cachedFn = null
            cachedApps = null
            inflight = null
          }
          return []
        })
    }
    void inflight?.then(list => {
      if (active) setState({ fn: fetchFn, apps: list })
    })
    return () => { active = false }
  }, [fetchFn])

  const ready = state?.fn === fetchFn
    ? state.apps
    : cachedFn === fetchFn && cachedApps
      ? cachedApps
      : null

  return {
    apps: ready ?? [],
    loaded: ready !== null,
    lastEditorId,
  }
}

export function resetExternalAppsCacheForTests(): void {
  cachedFn = null
  cachedApps = null
  inflight = null
}
