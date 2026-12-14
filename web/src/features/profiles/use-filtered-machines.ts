/* Filtering, sorting, and grouping hook for `OverviewMachines` (including tag filter). */
import { useMemo } from 'react'

import type { Overview, ProfileFolder, ProfileSummary } from '~/shared/api'
import {
  groupProfiles, metricsFromOverview, sortProfiles, usePinnedProfiles,
  type ProfileGroupBy, type ProfileSortBy,
} from '~/shared/profile-org'

import { ALL_FOLDER_TAB } from './OverviewFolders'
import type { MachineSort } from './overview-stats'

function normalizeSort(sort: ProfileSortBy | MachineSort): ProfileSortBy {
  if (sort === 'activity') return 'recent'
  if (sort === 'running') return 'status'
  return sort
}

/** Filters profiles by active tag and computes sorted/grouped machine lists for OverviewMachines. */
export function useFilteredMachines({
  profiles, folders, overview, groupBy, sort, selectedTab, selectedTag,
}: {
  profiles: ProfileSummary[] | null
  folders: ProfileFolder[]
  overview: Overview | null
  groupBy: ProfileGroupBy
  sort: ProfileSortBy | MachineSort
  selectedTab: string
  selectedTag: string | null
}) {
  const { pinned } = usePinnedProfiles()
  const sortBy = normalizeSort(sort)
  const metrics = useMemo(() => metricsFromOverview(overview), [overview])
  const folderById = useMemo(() => new Map(folders.map(f => [f.id, f])), [folders])
  const activeTab = selectedTab !== ALL_FOLDER_TAB && !folderById.has(selectedTab) ? ALL_FOLDER_TAB : selectedTab
  const allTags = useMemo(() => {
    if (!profiles) return []
    const set = new Set<string>()
    for (const p of profiles) for (const tag of p.tags ?? []) set.add(tag)
    return [...set].sort()
  }, [profiles])
  const activeTag = selectedTag && allTags.includes(selectedTag) ? selectedTag : null
  const filtered = useMemo(
    () => (profiles ? (activeTag ? profiles.filter(p => p.tags?.includes(activeTag)) : profiles) : null),
    [profiles, activeTag],
  )
  const ordered = useMemo(
    () => (filtered ? sortProfiles(filtered, sortBy, metrics, pinned) : null),
    [filtered, sortBy, metrics, pinned],
  )
  const grouped = useMemo(
    () => (filtered && (groupBy === 'status' || groupBy === 'location')
      ? groupProfiles(filtered, folders, groupBy, sortBy, metrics, pinned)
      : null),
    [filtered, folders, groupBy, sortBy, metrics, pinned],
  )
  const shown = ordered
    ? (groupBy === 'folders' && activeTab !== ALL_FOLDER_TAB ? ordered.filter(p => p.folder === activeTab) : ordered)
    : null
  const visibleOrder = useMemo(
    () => (grouped ? grouped.flatMap(g => g.items.map(p => p.id)) : (shown ?? []).map(p => p.id)),
    [grouped, shown],
  )
  return { pinned, sortBy, folderById, activeTab, allTags, activeTag, ordered, grouped, shown, visibleOrder }
}
