/* Paths in the machine as «Files» walks them: `/` and names joined by `/`
   (the core checks every one it is given). */
import type { FileEntry, FileRoot } from '~/shared/api'
import { locale, t } from '~/shared/i18n'

export const ROOT = '/'
export const TMP_ROOT = '/tmp'

/** Resolves an explorer root choice to its concrete absolute guest path. */
export function rootPath(kind: FileRoot, home: string): string {
  if (kind === 'home') return home
  if (kind === 'tmp') return TMP_ROOT
  return ROOT
}

/** Picks the most specific explorer root (`~`, `/tmp`, or `/`) containing `path`. */
export function rootForPath(path: string, home: string): FileRoot {
  if (path === home || path.startsWith(`${home}/`)) return 'home'
  if (path === TMP_ROOT || path.startsWith(`${TMP_ROOT}/`)) return 'tmp'
  return 'root'
}

export function join(folder: string, name: string): string {
  return folder === ROOT ? `/${name}` : `${folder}/${name}`
}

export function parent(path: string): string | null {
  if (path === ROOT) return null
  const at = path.lastIndexOf('/')
  return at <= 0 ? ROOT : path.slice(0, at)
}

/** The names from the root down. */
export function names(path: string): string[] {
  return path.split('/').filter(Boolean)
}

/** Every folder from the root to `path`, itself last. */
export function ancestors(path: string): string[] {
  const out = [ROOT]
  let at = ROOT
  for (const n of names(path)) {
    at = join(at, n)
    out.push(at)
  }
  return out
}

export function kindWord(e: FileEntry): string {
  if (e.kind === 'folder') return e.link ? t('Link to a folder') : t('Folder')
  if (e.kind === 'file') return e.link ? t('Link to a file') : t('File')
  return e.link ? t('Broken link') : t('Other')
}

/** A column the list is sorted by, and which way. */
export type Sort = { by: 'name' | 'size' | 'modified' | 'kind'; down: boolean }

export const BY_NAME: Sort = { by: 'name', down: false }

const RANK: Record<FileEntry['kind'], number> = { folder: 0, file: 1, other: 2 }

/** Folders first, always; then by the column (names as people read them:
 *  «file-2» before «file-10»), ties by name. */
export function sorted(entries: FileEntry[], sort: Sort): FileEntry[] {
  const collator = new Intl.Collator(locale(), { numeric: true, sensitivity: 'base' })
  const byName = (a: FileEntry, b: FileEntry) => collator.compare(a.name, b.name)
  const by: Record<Sort['by'], (a: FileEntry, b: FileEntry) => number> = {
    name: byName,
    size: (a, b) => (a.kind === 'file' ? a.size : -1) - (b.kind === 'file' ? b.size : -1),
    modified: (a, b) => (a.modified ?? 0) - (b.modified ?? 0),
    kind: (a, b) => collator.compare(kindWord(a), kindWord(b)),
  }
  const turn = sort.down ? -1 : 1
  return [...entries].sort((a, b) =>
    RANK[a.kind] - RANK[b.kind] || turn * by[sort.by](a, b) || turn * byName(a, b))
}

/** Shortest distinguishing parent-folder label for each file path that shares
 *  its basename with another open tab (e.g. `dev` vs `/tmp`, `/` vs `dev`,
 *  `dev/a` vs `/tmp/a`, `alpha` vs `beta`). Unique basenames are omitted. */
export function disambiguatedFolders(paths: readonly string[]): Map<string, string> {
  const byBase = new Map<string, string[]>()
  for (const p of paths) {
    const base = names(p).at(-1) ?? p
    const list = byBase.get(base)
    if (list) {
      if (!list.includes(p)) list.push(p)
    } else {
      byBase.set(base, [p])
    }
  }
  const out = new Map<string, string>()
  for (const group of byBase.values()) {
    if (group.length < 2) continue
    const dirs = group.map(p => names(parent(p) ?? ROOT))
    const maxDepth = Math.max(1, ...dirs.map(d => d.length))
    for (let depth = 1; depth <= maxDepth; depth++) {
      const labels = dirs.map(d => (d.length === 0 ? ROOT : depth >= d.length ? `/${d.join('/')}` : d.slice(-depth).join('/')))
      if (new Set(labels).size === group.length || depth === maxDepth) {
        group.forEach((p, i) => out.set(p, labels[i] ?? ROOT))
        break
      }
    }
  }
  return out
}
