/* «Files»'s tree as data (veil's `lib/fileTree.ts`, for the machine's paths):
   which rows show — the unfolded folders' entries, dot names left out when
   hidden — in the order the keys walk them, and the filter over the folders
   read so far: the names that match, with every folder above them unfolded
   so they show. The look is `FileTree.tsx`. */
import type { FileEntry } from '~/shared/api'
import { isHiddenName } from '~/shared/lib/file-kind'

import { join, names, parent, sorted, BY_NAME } from './paths'

/** How a file row opens a tab in the work area: preview (single click),
 *  pinned (double click, middle click, Enter), or pinned in a new split group
 *  (⌘-click). */
export type OpenMode = 'preview' | 'keep' | 'group'

/** A folder as read: its entries, or why it could not be. */
export type Read = { entries: FileEntry[]; more: number; unnamed: number } | { error: string }

export type Row = { path: string; entry: FileEntry; depth: number }

/** The entries of a folder as shown: folders first, by name; dot names only
 *  when they are listed. */
export function shownEntries(entries: FileEntry[], showHidden: boolean): FileEntry[] {
  return sorted(entries.filter(e => showHidden || !isHiddenName(e.name)), BY_NAME)
}

/** Whether a row is a folder the tree can unfold (a link to one too). */
export function isFolder(e: FileEntry): boolean {
  return e.kind === 'folder'
}

/** The rows from `root` down, as drawn: a folder's entries under it while it
 *  is unfolded and read; `keep` filters (the filter's matches). */
export function visibleRows(root: string, read: ReadonlyMap<string, Read>, isOpen: (path: string) => boolean,
  showHidden: boolean, keep: ((path: string) => boolean) | null = null): Row[] {
  const out: Row[] = []
  const walk = (folder: string, depth: number) => {
    const got = read.get(folder)
    if (!got || 'error' in got) return
    for (const entry of shownEntries(got.entries, showHidden)) {
      const path = join(folder, entry.name)
      if (keep && !keep(path)) continue
      out.push({ path, entry, depth })
      if (isFolder(entry) && isOpen(path)) walk(path, depth + 1)
    }
  }
  walk(root, 0)
  return out
}

/** The filter over the folders read: the paths to show (each match and the
 *  folders above it, under `root`) and the folders to unfold. Empty text —
 *  `null`, no filter. */
export function filterTree(root: string, read: ReadonlyMap<string, Read>, text: string, showHidden: boolean):
  { show: Set<string>; expand: Set<string> } | null {
  const q = text.trim().toLowerCase()
  if (!q) return null
  const show = new Set<string>()
  const expand = new Set<string>()
  for (const [folder, got] of read) {
    if ('error' in got || !within(root, folder)) continue
    for (const e of got.entries) {
      if ((!showHidden && isHiddenName(e.name)) || !e.name.toLowerCase().includes(q)) continue
      const path = join(folder, e.name)
      show.add(path)
      for (let up = parent(path); up && up !== root && within(root, up); up = parent(up)) {
        show.add(up)
        expand.add(up)
      }
    }
  }
  return { show, expand }
}

/** Whether `path` is `root` or under it. */
export function within(root: string, path: string): boolean {
  if (root === '/' || path === root) return true
  return path.startsWith(`${root}/`)
}

/** The folders from just under `root` down to `path`'s own folder, to unfold
 *  so `path` shows. */
export function foldersTo(root: string, path: string): string[] {
  const out: string[] = []
  for (let up = parent(path); up && up !== root && within(root, up); up = parent(up)) out.unshift(up)
  return out
}

/** A path's name, `/` for the root. */
export function nameOf(path: string): string {
  return names(path).at(-1) ?? '/'
}
