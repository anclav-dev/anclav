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

/** `/`, `/tmp` and the home: never renamed, deleted or moved. */
export function isProtectedRoot(path: string, homePath: string): boolean {
  const normHome = homePath.length > 1 && homePath.endsWith('/') ? homePath.slice(0, -1) : homePath
  return path === '/' || path === '/tmp' || path === normHome
}

/** `~/work` of the home. */
function workOf(homePath: string): string {
  return `${homePath.replace(/\/$/, '')}/work`
}

/** Where projects live: `~/work`, what holds it, or a synced project's folder
 *  (`~/work/<one of projects>`). */
function isProjectRoot(path: string, work: string, projects: readonly string[]): boolean {
  return within(path, work) || (parent(path) === work && projects.includes(nameOf(path)))
}

/** Whether `from` or a folder it is in is a link, up to `~/work` or what holds
 *  it: links on the way to `~/work` are the projects' own way. */
function linkOnTheWay(from: string, work: string, read: ReadonlyMap<string, Read>): boolean {
  for (let at = from, up = parent(at); up && !within(at, work); at = up, up = parent(at)) {
    const got = read.get(up)
    const name = nameOf(at)
    if (got && !('error' in got) && got.entries.some(e => e.name === name && e.link)) return true
  }
  return false
}

/** A folder that can become a project (the core refuses the rest as well):
 *  not a root, not a project root, not a folder inside one of `~/work`'s, and
 *  not a link or a folder reached through one (it may lead into a project). */
export function canSyncFolder(path: string, homePath: string, projects: readonly string[],
  read: ReadonlyMap<string, Read>): boolean {
  const work = workOf(homePath)
  const insideAProject = within(work, path) && parent(path) !== work
  if (isProtectedRoot(path, homePath) || isProjectRoot(path, work, projects) || insideAProject) return false
  return !linkOnTheWay(path, work, read)
}

/** An entry that can be renamed or deleted here (the core refuses the rest as
 *  well): not a root, not a project root, and not one of a root's names reached
 *  through a link (it may really be that root). Sync would carry the loss to
 *  this computer; a project goes only by stopping its sync. */
export function canChangeEntry(path: string, homePath: string, projects: readonly string[],
  read: ReadonlyMap<string, Read>): boolean {
  const work = workOf(homePath)
  if (isProtectedRoot(path, homePath) || isProjectRoot(path, work, projects)) return false
  const name = nameOf(path)
  const namedAsARoot = names(work).includes(name) || projects.includes(name)
  const above = parent(path)
  return !(namedAsARoot && above !== null && linkOnTheWay(above, work, read))
}
