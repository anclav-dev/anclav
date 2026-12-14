/* Pure grouping, sorting and sanitized localStorage persistence for profiles
   (shared between the Sidebar list and the Home Machines view). */
import { useCallback, useSyncExternalStore } from 'react'

import type { Glance, Overview, ProfileFolder, ProfileSummary } from './api-types'
import { locale, t } from './i18n'
import { STORAGE_KEYS, readStored, writeStored, writeStoredJson, type StorageLike } from './storage'

export type ProfileGroupBy = 'folders' | 'status' | 'location' | 'none'
export type ProfileSortBy = 'name' | 'recent' | 'status' | 'disk'

export const PROFILE_GROUP_BY: readonly ProfileGroupBy[] = ['folders', 'status', 'location', 'none']
export const PROFILE_SORT_BY: readonly ProfileSortBy[] = ['name', 'recent', 'status', 'disk']

export const DEFAULT_GROUP_BY: ProfileGroupBy = 'folders'
export const DEFAULT_SORT_BY: ProfileSortBy = 'name'

const MIB_BYTES = 1024 * 1024

export function isProfileGroupBy(value: unknown): value is ProfileGroupBy {
  return value === 'folders' || value === 'status' || value === 'location' || value === 'none'
}

export function isProfileSortBy(value: unknown): value is ProfileSortBy {
  return value === 'name' || value === 'recent' || value === 'status' || value === 'disk'
}

export type ProfileOrgPrefs = {
  groupBy: ProfileGroupBy
  sortBy: ProfileSortBy
}

/** Reads persisted organization preferences, falling back safely on missing or corrupt values. */
export function readProfileOrgPrefs(store?: StorageLike | null): ProfileOrgPrefs {
  const rawGroup = store === undefined ? readStored(STORAGE_KEYS.profileGroupBy) : readStored(STORAGE_KEYS.profileGroupBy, store)
  const rawSort = store === undefined ? readStored(STORAGE_KEYS.profileSortBy) : readStored(STORAGE_KEYS.profileSortBy, store)
  let sortBy: ProfileSortBy = isProfileSortBy(rawSort) ? rawSort : DEFAULT_SORT_BY
  if (!isProfileSortBy(rawSort)) {
    const legacy = store === undefined ? readStored(STORAGE_KEYS.overviewSort) : readStored(STORAGE_KEYS.overviewSort, store)
    if (legacy === 'activity') sortBy = 'recent'
    else if (legacy === 'running') sortBy = 'status'
    else if (legacy === 'name') sortBy = 'name'
  }
  return {
    groupBy: isProfileGroupBy(rawGroup) ? rawGroup : DEFAULT_GROUP_BY,
    sortBy,
  }
}

export function writeProfileGroupBy(groupBy: ProfileGroupBy, store?: StorageLike | null): void {
  if (store === undefined) writeStored(STORAGE_KEYS.profileGroupBy, groupBy)
  else writeStored(STORAGE_KEYS.profileGroupBy, groupBy, store)
}

export function writeProfileSortBy(sortBy: ProfileSortBy, store?: StorageLike | null): void {
  if (store === undefined) writeStored(STORAGE_KEYS.profileSortBy, sortBy)
  else writeStored(STORAGE_KEYS.profileSortBy, sortBy, store)
}

export type ProfileSortMetrics = {
  busySince?: number
  lastUsed?: number
  diskBytes?: number
}

/** Builds a metrics map from an Overview snapshot for recent & disk sorting. */
export function metricsFromOverview(overview: Overview | null): ReadonlyMap<string, ProfileSortMetrics> | undefined {
  if (!overview) return undefined
  const map = new Map<string, ProfileSortMetrics>()
  for (const g of overview.profiles) {
    map.set(g.id, { busySince: g.busySince, lastUsed: g.lastUsed, diskBytes: g.diskBytes })
  }
  return map
}

const STATE_ORDER: Record<ProfileSummary['state'], number> = {
  running: 0,
  starting: 1,
  stopping: 2,
  failed: 3,
  stopped: 4,
}

function compareByName(a: ProfileSummary, b: ProfileSummary): number {
  return a.name.localeCompare(b.name, locale(), { sensitivity: 'base' })
}

function recentRank(p: ProfileSummary, metrics?: ProfileSortMetrics): number {
  if (metrics?.busySince !== undefined) return Number.MAX_SAFE_INTEGER
  if (p.state === 'running') return Number.MAX_SAFE_INTEGER - 1
  return metrics?.lastUsed ?? p.lastUsed ?? -1
}

function diskRank(p: ProfileSummary, metrics?: ProfileSortMetrics): number {
  if (metrics?.diskBytes !== undefined) return metrics.diskBytes
  return (p.diskMib ?? 0) * MIB_BYTES
}

/** Returns a newly sorted array of profiles without mutating the input.
 *  When `pinned` is provided, pinned profiles float to the top while keeping
 *  relative sort order within pinned and within unpinned items. */
export function sortProfiles(
  profiles: readonly ProfileSummary[],
  sortBy: ProfileSortBy,
  metrics?: ReadonlyMap<string, ProfileSortMetrics>,
  pinned?: ReadonlySet<string>,
): ProfileSummary[] {
  const copy = [...profiles]
  const byMetric = (a: ProfileSummary, b: ProfileSummary): number => {
    switch (sortBy) {
      case 'name':
        return compareByName(a, b)
      case 'status':
        return STATE_ORDER[a.state] - STATE_ORDER[b.state] || compareByName(a, b)
      case 'recent':
        return recentRank(b, metrics?.get(b.id)) - recentRank(a, metrics?.get(a.id)) || compareByName(a, b)
      case 'disk':
        return diskRank(b, metrics?.get(b.id)) - diskRank(a, metrics?.get(a.id)) || compareByName(a, b)
    }
  }
  if (!pinned || pinned.size === 0) return copy.sort(byMetric)
  return copy.sort((a, b) => (pinned.has(b.id) ? 1 : 0) - (pinned.has(a.id) ? 1 : 0) || byMetric(a, b))
}

export type ProfileGroup = {
  key: string
  kind: 'folder' | 'ungrouped' | 'status' | 'location' | 'all'
  label: string
  folder?: ProfileFolder
  statusKind?: 'running' | 'stopped'
  locationKind?: 'local' | 'server'
  items: ProfileSummary[]
}

function isRunningGroup(state: ProfileSummary['state']): boolean {
  return state === 'running' || state === 'starting' || state === 'stopping'
}

/** Groups and sorts profiles according to `groupBy`, `sortBy`, and optional `pinned` set. */
export function groupProfiles(
  profiles: readonly ProfileSummary[],
  folders: readonly ProfileFolder[],
  groupBy: ProfileGroupBy,
  sortBy: ProfileSortBy,
  metrics?: ReadonlyMap<string, ProfileSortMetrics>,
  pinned?: ReadonlySet<string>,
): ProfileGroup[] {
  const sorted = sortProfiles(profiles, sortBy, metrics, pinned)

  if (groupBy === 'none') {
    return [{ key: 'all', kind: 'all', label: '', items: sorted }]
  }

  if (groupBy === 'folders') {
    if (folders.length === 0) {
      return [{ key: 'all', kind: 'all', label: '', items: sorted }]
    }
    const folderIds = new Set(folders.map(f => f.id))
    const groups: ProfileGroup[] = folders.map(folder => ({
      key: `folder:${folder.id}`,
      kind: 'folder',
      label: folder.name,
      folder,
      items: sorted.filter(p => p.folder === folder.id),
    }))
    const ungrouped = sorted.filter(p => !p.folder || !folderIds.has(p.folder))
    if (ungrouped.length > 0) {
      groups.push({ key: 'ungrouped', kind: 'ungrouped', label: t('Ungrouped'), items: ungrouped })
    }
    return groups
  }

  if (groupBy === 'status') {
    const running = sorted.filter(p => isRunningGroup(p.state))
    const stopped = sorted.filter(p => !isRunningGroup(p.state))
    const groups: ProfileGroup[] = []
    if (running.length > 0) {
      groups.push({ key: 'status:running', kind: 'status', statusKind: 'running', label: t('Running'), items: running })
    }
    if (stopped.length > 0) {
      groups.push({ key: 'status:stopped', kind: 'status', statusKind: 'stopped', label: t('Stopped'), items: stopped })
    }
    return groups
  }

  // `location`: This computer first, then each distinct server sorted by name.
  const localItems = sorted.filter(p => p.location !== 'server')
  const serverBuckets = new Map<string, ProfileSummary[]>()
  for (const p of sorted) {
    if (p.location !== 'server') continue
    const name = p.serverName?.trim() || t('Server')
    const list = serverBuckets.get(name)
    if (list) list.push(p)
    else serverBuckets.set(name, [p])
  }
  const groups: ProfileGroup[] = []
  if (localItems.length > 0) {
    groups.push({ key: 'location:local', kind: 'location', locationKind: 'local', label: t('This computer'), items: localItems })
  }
  const serverNames = [...serverBuckets.keys()].sort((a, b) => a.localeCompare(b, locale(), { sensitivity: 'base' }))
  for (const name of serverNames) {
    groups.push({
      key: `location:server:${name}`,
      kind: 'location',
      locationKind: 'server',
      label: name,
      items: serverBuckets.get(name) ?? [],
    })
  }
  return groups
}

export function groupByLabel(groupBy: ProfileGroupBy): string {
  switch (groupBy) {
    case 'folders': return t('Folders')
    case 'status': return t('Status')
    case 'location': return t('Location')
    case 'none': return t('None')
  }
}

export function sortByLabel(sortBy: ProfileSortBy): string {
  switch (sortBy) {
    case 'name': return t('Name')
    case 'recent': return t('Recent')
    case 'status': return t('Status')
    case 'disk': return t('Disk')
  }
}

// Shared reactive store so Sidebar and Home stay in sync on group/sort changes.
let cachedPrefs: ProfileOrgPrefs | null = null
const listeners = new Set<() => void>()

function currentPrefs(): ProfileOrgPrefs {
  cachedPrefs ??= readProfileOrgPrefs()
  return cachedPrefs
}

function notifyPrefs(): void {
  for (const listener of listeners) listener()
}

function subscribePrefs(listener: () => void): () => void {
  listeners.add(listener)
  return () => { listeners.delete(listener) }
}

// Shared reactive store for pinned profiles across Sidebar, ProfileNav, and Overview.
let cachedPinnedSet: ReadonlySet<string> | null = null
const pinnedListeners = new Set<() => void>()
let pinnedWindowListening = false

/** Reads persisted pinned profile ids, deduplicating and falling back safely on corrupt data. */
export function readPinnedProfiles(store?: StorageLike | null): string[] {
  const raw = store === undefined
    ? readStored(STORAGE_KEYS.pinnedProfiles)
    : readStored(STORAGE_KEYS.pinnedProfiles, store)
  if (!raw) return []
  try {
    const parsed: unknown = JSON.parse(raw)
    if (!Array.isArray(parsed)) return []
    const seen = new Set<string>()
    const out: string[] = []
    for (const item of parsed) {
      if (typeof item === 'string' && item.length > 0 && !seen.has(item)) {
        seen.add(item)
        out.push(item)
      }
    }
    return out
  } catch {
    return []
  }
}

export function writePinnedProfiles(ids: readonly string[], store?: StorageLike | null): void {
  const unique = [...new Set(ids.filter(id => id.length > 0))]
  if (store === undefined) writeStoredJson(STORAGE_KEYS.pinnedProfiles, unique)
  else writeStoredJson(STORAGE_KEYS.pinnedProfiles, unique, store)
}

function currentPinnedSet(): ReadonlySet<string> {
  cachedPinnedSet ??= new Set(readPinnedProfiles())
  return cachedPinnedSet
}

function notifyPinned(): void {
  for (const listener of pinnedListeners) listener()
}

function sameSet(a: ReadonlySet<string> | null, b: readonly string[]): boolean {
  if (!a || a.size !== b.length) return false
  for (const id of b) if (!a.has(id)) return false
  return true
}

function syncPinnedFromStorage(): void {
  const next = readPinnedProfiles()
  if (sameSet(cachedPinnedSet, next)) return
  cachedPinnedSet = new Set(next)
  notifyPinned()
}

function ensurePinnedWindowListeners(): void {
  if (pinnedWindowListening || typeof window === 'undefined') return
  pinnedWindowListening = true
  window.addEventListener('storage', e => {
    if (e.key === null || e.key === STORAGE_KEYS.pinnedProfiles.name) syncPinnedFromStorage()
  })
}

function subscribePinned(listener: () => void): () => void {
  ensurePinnedWindowListeners()
  pinnedListeners.add(listener)
  return () => { pinnedListeners.delete(listener) }
}

function commitPinned(nextIds: string[]): void {
  writePinnedProfiles(nextIds)
  cachedPinnedSet = new Set(nextIds)
  notifyPinned()
}

/** Toggles whether `id` is pinned and notifies all subscribers. */
export function togglePinnedProfile(id: string): void {
  const current = [...currentPinnedSet()]
  const next = current.includes(id) ? current.filter(x => x !== id) : [...current, id]
  commitPinned(next)
}

/** Removes `id` from pinned profiles if present (e.g. after deletion). */
export function unpinProfile(id: string): void {
  const current = [...currentPinnedSet()]
  if (!current.includes(id)) return
  commitPinned(current.filter(x => x !== id))
}

/** Pins or unpins a batch of profile ids in one storage write. */
export function setProfilesPinned(ids: readonly string[], pin: boolean): void {
  if (ids.length === 0) return
  const set = new Set(currentPinnedSet())
  for (const id of ids) {
    if (pin) set.add(id)
    else set.delete(id)
  }
  commitPinned([...set])
}

/** Reactive hook for pinned profiles synced across Sidebar, ProfileNav, and Overview. */
export function usePinnedProfiles(): {
  pinned: ReadonlySet<string>
  isPinned: (id: string) => boolean
  togglePin: (id: string) => void
} {
  const pinned = useSyncExternalStore(subscribePinned, currentPinnedSet)
  const isPinned = useCallback((id: string) => pinned.has(id), [pinned])
  const togglePin = useCallback((id: string) => { togglePinnedProfile(id) }, [])
  return { pinned, isPinned, togglePin }
}

/** Resets in-memory caches so tests that mutate storage see fresh values. */
export function resetProfileOrgCacheForTests(): void {
  cachedPrefs = null
  cachedPinnedSet = null
}

/** Shared hook for persisted profile grouping & sorting preferences. */
export function useProfileOrgPrefs(): {
  groupBy: ProfileGroupBy
  sortBy: ProfileSortBy
  setGroupBy: (next: ProfileGroupBy) => void
  setSortBy: (next: ProfileSortBy) => void
} {
  const prefs = useSyncExternalStore(subscribePrefs, currentPrefs)
  const setGroupBy = useCallback((next: ProfileGroupBy) => {
    writeProfileGroupBy(next)
    cachedPrefs = { ...currentPrefs(), groupBy: next }
    notifyPrefs()
  }, [])
  const setSortBy = useCallback((next: ProfileSortBy) => {
    writeProfileSortBy(next)
    cachedPrefs = { ...currentPrefs(), sortBy: next }
    notifyPrefs()
  }, [])
  return { ...prefs, setGroupBy, setSortBy }
}

export type { Glance }
