/* Per-profile Control Hub layout preferences backed by `STORAGE_KEYS.hubLayout`:
   stores only explicit per-profile overrides for the 3 Control Hub blocks so
   preset defaults (`AI Agent`, `Private Browser`, `Clean Linux`) adapt cleanly
   as profile state changes, and `Reset to default` / profile deletion leaves
   zero stale storage behind. */
import { useMemo, useSyncExternalStore } from 'react'

import { isBrowserOnlyProfile, type ProfileModeInput } from './profile-modes'
import { STORAGE_KEYS, readStored, removeStored, writeStoredJson, type StorageLike } from './storage'

export type HubBlockKey = 'projects' | 'isolatedBrowser' | 'connectedModules'

export type HubLayoutOverrides = Partial<Record<HubBlockKey, boolean>>

export type HubLayoutDefaults = {
  projects: boolean
  isolatedBrowser: boolean
  connectedModules: boolean
}

export type ResolvedHubLayout = HubLayoutDefaults & {
  overrides: HubLayoutOverrides
  hasOverrides: boolean
}

export type HubLayoutProfileInput = Exclude<ProfileModeInput, null | undefined> & {
  id: string
}

const VALID_BLOCKS: readonly HubBlockKey[] = [
  'projects',
  'isolatedBrowser',
  'connectedModules',
]

const EMPTY_OVERRIDES: HubLayoutOverrides = Object.freeze({})

const FORBIDDEN_KEYS = new Set(['__proto__', 'constructor', 'prototype'])

type OverridesMap = Record<string, HubLayoutOverrides>

let cachedMap: OverridesMap | null = null
const listeners = new Set<() => void>()
let windowListening = false

function isSafeProfileKey(key: string): boolean {
  return key.length > 0 && !FORBIDDEN_KEYS.has(key)
}

function emptyOverridesMap(): OverridesMap {
  return Object.create(null) as OverridesMap
}

function sanitizeOverrides(raw: unknown): HubLayoutOverrides | null {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return null
  const record = raw as Record<string, unknown>
  const out: HubLayoutOverrides = {}
  for (const key of VALID_BLOCKS) {
    if (Object.hasOwn(record, key) && typeof record[key] === 'boolean') out[key] = record[key]
  }
  return Object.keys(out).length > 0 ? Object.freeze(out) : null
}

function readOverridesMap(store?: StorageLike | null): OverridesMap {
  const raw = store === undefined
    ? readStored(STORAGE_KEYS.hubLayout)
    : readStored(STORAGE_KEYS.hubLayout, store)
  if (!raw) return emptyOverridesMap()
  try {
    const parsed: unknown = JSON.parse(raw)
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return emptyOverridesMap()
    const out = emptyOverridesMap()
    for (const [profileId, entry] of Object.entries(parsed as Record<string, unknown>)) {
      if (!isSafeProfileKey(profileId)) continue
      const clean = sanitizeOverrides(entry)
      if (clean) out[profileId] = clean
    }
    return out
  } catch {
    return emptyOverridesMap()
  }
}

function writeOverridesMap(map: OverridesMap, store?: StorageLike | null): void {
  const isEmpty = Object.keys(map).length === 0
  if (store === undefined) {
    if (isEmpty) removeStored(STORAGE_KEYS.hubLayout)
    else writeStoredJson(STORAGE_KEYS.hubLayout, map)
  } else if (isEmpty) {
    removeStored(STORAGE_KEYS.hubLayout, store)
  } else {
    writeStoredJson(STORAGE_KEYS.hubLayout, map, store)
  }
}

function currentMap(): OverridesMap {
  cachedMap ??= readOverridesMap()
  return cachedMap
}

function notify(): void {
  for (const fn of listeners) fn()
}

function syncFromStorage(): void {
  cachedMap = readOverridesMap()
  notify()
}

function ensureWindowListener(): void {
  if (windowListening || typeof window === 'undefined') return
  windowListening = true
  window.addEventListener('storage', e => {
    if (e.key === null || e.key === STORAGE_KEYS.hubLayout.name) syncFromStorage()
  })
}

function subscribe(fn: () => void): () => void {
  ensureWindowListener()
  listeners.add(fn)
  return () => { listeners.delete(fn) }
}

function commitMap(next: OverridesMap): void {
  cachedMap = next
  writeOverridesMap(next)
  notify()
}

/** Natural Control Hub preset defaults for `AI Agent`, `Private Browser`, and `Clean Linux`. */
export function defaultHubLayout(profile?: ProfileModeInput): HubLayoutDefaults {
  if (isBrowserOnlyProfile(profile)) {
    return {
      projects: (profile?.projects ?? 0) > 0,
      isolatedBrowser: true,
      connectedModules: true,
    }
  }
  return {
    projects: true,
    isolatedBrowser: false,
    connectedModules: true,
  }
}

/** Resolves effective Control Hub block flags from preset defaults plus per-profile overrides. */
export function resolveHubLayout(
  profile: ProfileModeInput,
  overrides: HubLayoutOverrides = EMPTY_OVERRIDES,
): ResolvedHubLayout {
  const defaults = defaultHubLayout(profile)
  return {
    projects: overrides.projects ?? defaults.projects,
    isolatedBrowser: overrides.isolatedBrowser ?? defaults.isolatedBrowser,
    connectedModules: overrides.connectedModules ?? defaults.connectedModules,
    overrides,
    hasOverrides: Object.keys(overrides).length > 0,
  }
}

/** Subscribes to per-profile Control Hub layout overrides and resolves them against preset defaults. */
export function useHubLayout(profile: HubLayoutProfileInput): ResolvedHubLayout {
  const overrides = useSyncExternalStore(
    subscribe,
    () => {
      if (!isSafeProfileKey(profile.id)) return EMPTY_OVERRIDES
      const map = currentMap()
      return Object.hasOwn(map, profile.id) ? map[profile.id] : EMPTY_OVERRIDES
    },
    () => EMPTY_OVERRIDES,
  )
  const agentsEnabled = profile.agentsEnabled
  const browserCap = profile.browserCap
  const hasBrowserComponent = profile.components ? profile.components.includes('browser') : undefined
  const projects = profile.projects
  return useMemo(() => resolveHubLayout(
    {
      agentsEnabled,
      browserCap,
      components: hasBrowserComponent === undefined ? undefined : (hasBrowserComponent ? ['browser'] : []),
      projects,
    },
    overrides,
  ), [agentsEnabled, browserCap, hasBrowserComponent, projects, overrides])
}

/** Sets or clears (`undefined`) a single block override for `profileId`. */
export function setHubBlock(profileId: string, block: HubBlockKey, value: boolean | undefined): void {
  if (!isSafeProfileKey(profileId)) return
  const map = currentMap()
  const prev = Object.hasOwn(map, profileId) ? map[profileId] : undefined
  const currentVal = prev?.[block]
  if (currentVal === value) return

  const nextProfile: HubLayoutOverrides = { ...prev }
  if (value === undefined) delete nextProfile[block]
  else nextProfile[block] = value

  if (Object.keys(nextProfile).length === 0) {
    if (!Object.hasOwn(map, profileId)) return
    const next = emptyOverridesMap()
    for (const [id, entry] of Object.entries(map)) {
      if (id !== profileId) next[id] = entry
    }
    commitMap(next)
    return
  }
  const next = Object.assign(emptyOverridesMap(), map)
  next[profileId] = Object.freeze(nextProfile)
  commitMap(next)
}

/** Clears all per-profile Control Hub overrides back to preset defaults. */
export function resetHubLayout(profileId: string): void {
  if (!isSafeProfileKey(profileId)) return
  const map = currentMap()
  if (!Object.hasOwn(map, profileId)) return
  const next = emptyOverridesMap()
  for (const [id, entry] of Object.entries(map)) {
    if (id !== profileId) next[id] = entry
  }
  commitMap(next)
}

/** Removes persisted layout overrides for a deleted profile so zero stale storage remains. */
export function forgetHubLayout(profileId: string): void {
  resetHubLayout(profileId)
}

/** Drops persisted layout overrides for any profile id no longer present in `validIds`. */
export function pruneHubLayouts(validIds: ReadonlySet<string>): void {
  const map = currentMap()
  const keys = Object.keys(map)
  if (!keys.some(id => !validIds.has(id))) return
  const next = emptyOverridesMap()
  for (const id of keys) {
    if (validIds.has(id)) next[id] = map[id]
  }
  commitMap(next)
}

/** For tests: drops the in-memory cache so the next read re-hydrates from storage. */
export function resetHubLayoutStoreForTests(): void {
  cachedMap = null
  notify()
}
