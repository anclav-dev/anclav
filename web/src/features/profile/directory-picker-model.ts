/* Pure state and path helpers for the in-app host directory picker:
   breadcrumbs, live filter extraction, entry filtering, and project slug
   suggestion matching `anclav_domain::ProjectName::from_folder`. */
import type { HostDirEntry, HostDirListing } from '~/shared/api'

/** Maximum length of a guest project name (`crates/domain/src/project.rs`). */
const PROJECT_NAME_MAX = 64

export type Breadcrumb = { label: string; path: string }

/** Splits `current` into clickable crumbs rooted at `~` when inside `home`. */
export function buildBreadcrumbs(current: string, home: string): Breadcrumb[] {
  if (!current) return []
  const normHome = home.length > 1 && home.endsWith('/') ? home.slice(0, -1) : home
  const normCur = current.length > 1 && current.endsWith('/') ? current.slice(0, -1) : current
  if (normHome && (normCur === normHome || normCur.startsWith(`${normHome}/`))) {
    const crumbs: Breadcrumb[] = [{ label: '~', path: normHome }]
    const rest = normCur.slice(normHome.length).split('/').filter(Boolean)
    let acc = normHome
    for (const part of rest) {
      acc = `${acc}/${part}`
      crumbs.push({ label: part, path: acc })
    }
    return crumbs
  }
  const crumbs: Breadcrumb[] = [{ label: '/', path: '/' }]
  const parts = normCur.split('/').filter(Boolean)
  let acc = ''
  for (const part of parts) {
    acc = `${acc}/${part}`
    crumbs.push({ label: part, path: acc })
  }
  return crumbs
}

/** Extracts the live subdirectory filter from the unified path/filter input.
 *  Typing a name directly (`enc`) or appending after the current path
 *  (`~/Code/enc`) filters the current listing; editing another absolute path
 *  leaves the current list unfiltered until Enter navigates. */
export function extractFilterQuery(inputValue: string, listing: HostDirListing | null): string {
  if (!listing) return ''
  const trimmed = inputValue.trim()
  if (!trimmed || trimmed === listing.displayCurrent || trimmed === listing.current) return ''
  const displayPrefix = listing.displayCurrent.endsWith('/') ? listing.displayCurrent : `${listing.displayCurrent}/`
  if (trimmed.startsWith(displayPrefix)) {
    const rest = trimmed.slice(displayPrefix.length)
    return rest.includes('/') ? '' : rest
  }
  const fullPrefix = listing.current.endsWith('/') ? listing.current : `${listing.current}/`
  if (trimmed.startsWith(fullPrefix)) {
    const rest = trimmed.slice(fullPrefix.length)
    return rest.includes('/') ? '' : rest
  }
  if (trimmed.startsWith('~') || trimmed.startsWith('/')) return ''
  return trimmed
}

/** Whether pressing Enter in the path bar should navigate to the typed path. */
export function isNavigablePathInput(inputValue: string, listing: HostDirListing | null): boolean {
  const trimmed = inputValue.trim()
  if (!trimmed || (!trimmed.startsWith('~') && !trimmed.startsWith('/'))) return false
  if (!listing) return true
  return trimmed !== listing.displayCurrent && trimmed !== listing.current
}

/** Case-insensitive substring filter over subdirectories. */
export function filterEntries(entries: readonly HostDirEntry[], query: string): HostDirEntry[] {
  const needle = query.trim().toLowerCase()
  if (!needle) return [...entries]
  return entries.filter(e => e.name.toLowerCase().includes(needle))
}

/** Derives a safe guest project folder slug from a host folder path. */
export function suggestProjectName(path: string): string {
  const trimmed = path.length > 1 && path.endsWith('/') ? path.slice(0, -1) : path
  const raw = trimmed.split('/').pop() ?? ''
  const slug = raw
    .replace(/[^A-Za-z0-9._-]+/g, '-')
    .replace(/^[.-]+/, '')
    .replace(/-+$/, '')
    .slice(0, PROJECT_NAME_MAX)
  return slug || 'project'
}

/** Shortens `home` prefix to `~` for quiet footer display. */
export function shortenHomePath(path: string, home: string | null): string {
  if (!home) return path
  const normHome = home.length > 1 && home.endsWith('/') ? home.slice(0, -1) : home
  if (path === normHome) return '~'
  if (path.startsWith(`${normHome}/`)) return `~/${path.slice(normHome.length + 1)}`
  return path
}
