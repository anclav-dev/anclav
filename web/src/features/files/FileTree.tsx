/* The machine's files as a tree in the right panel: a filter field on top with
   upload, «collapse all» and «⋯» (reload, hidden files), the root's name,
   then 24 px rows — a folder's chevron and icon,
   a file's icon by its kind, dot names greyed — indented by depth. A folder
   unfolds on a click, read then; a file opens as a preview tab on a single
   click, a pinned tab on a double click or middle click, and pinned in a new
   split group on ⌘-click. The filter works over the folders read. Keys: ↑↓
   move, → unfolds, ← folds or goes up, Enter opens pinned. Right click: open,
   download, upload into a folder, new folder, rename, delete (never on a
   project's root: a project goes by stopping its sync). */
import { useMemo, useRef, useState, type KeyboardEvent, type ReactNode, type RefObject } from 'react'
import { ChevronsDownUpIcon, EllipsisIcon, SearchIcon, UploadIcon } from 'lucide-react'

import type { FileEntry } from '~/shared/api'
import { t } from '~/shared/i18n'
import { tidy, type MenuEntry } from '~/shared/lib/context-menu'
import { IconButton } from '~/shared/ui/button'
import { useContextItems } from '~/shared/ui/context-menu'
import { Input } from '~/shared/ui/input'
import { Menu, MenuCheckboxItem, MenuItem, MenuPopup, MenuSeparator, MenuTrigger } from '~/shared/ui/menu'
import { ShortcutHint } from '~/shared/ui/shortcut-hint'

import { parent } from './paths'
import { TreeRows } from './TreeRows'
import {
  canChangeEntry, canSyncFolder, filterTree, isFolder, nameOf, visibleRows, type OpenMode, type Read, type Row,
} from './tree-model'
import type { useTree } from './useTree'
import { FullText } from '~/shared/ui/hint'

export type TreeActions = {
  download: (folder: string, e: FileEntry) => void
  upload: (folder: string) => void
  paste: (folder: string) => void
  rename: (path: string, to: string) => void
  make: (folder: string, name: string) => void
  remove: (path: string, e: FileEntry) => void
  /** «Sync with this computer» for a folder, when the page offers it. */
  sync?: (path: string) => void
}

export function FileTree({ homePath, projects, root, tree, showHidden, picked, revealSeq = 0, filterRef, onPick, onOpen, actions,
  onUpload, onPaste, onShowHidden }: {
  homePath: string
  /** The profile's projects' names: their `~/work/<name>` folders sync already. */
  projects: readonly string[]
  root: string
  tree: ReturnType<typeof useTree>
  showHidden: boolean
  /** The row picked (a file or a folder). */
  picked: string | null
  /** Incremented when a file is revealed from a FilePane. */
  revealSeq?: number
  /** Ref for the filter input (focused by ⇧⌘F). */
  filterRef?: RefObject<HTMLInputElement | null>
  onPick: (path: string | null) => void
  /** A file opened with its target mode (preview, pinned, or new split group). */
  onOpen: (path: string, mode: OpenMode) => void
  actions: TreeActions
  /** Upload into the folder picked (or the picked file's). */
  onUpload: () => void
  /** Paste host clipboard files/image into the folder picked (or home). */
  onPaste: () => void
  onShowHidden: (on: boolean) => void
}) {
  const [typed, setTyped] = useState('')
  const [seenReveal, setSeenReveal] = useState(revealSeq)
  if (revealSeq !== seenReveal) {
    setSeenReveal(revealSeq)
    if (typed) setTyped('')
  }
  const [editing, setEditing] = useState<string | null>(null)
  /** The folder a new folder is being named in. */
  const [making, setMaking] = useState<string | null>(null)
  const box = useRef<HTMLDivElement | null>(null)
  const filter = useMemo(() => filterTree(root, tree.read, typed, showHidden), [root, tree.read, typed, showHidden])
  const isOpen = (path: string) => tree.open.has(path) || Boolean(filter?.expand.has(path)) || making === path
  const rows = visibleRows(root, tree.read, isOpen, showHidden, filter ? p => filter.show.has(p) : null)

  const activate = (row: Row, mode: OpenMode) => {
    onPick(row.path)
    if (isFolder(row.entry)) tree.unfold(row.path, !isOpen(row.path))
    else if (row.entry.kind === 'file') onOpen(row.path, mode)
  }
  const startMaking = (folder: string) => {
    if (folder !== root) tree.unfold(folder, true)
    setMaking(folder)
  }

  useContextItems(box, e => {
    const path = (e.target as Element).closest<HTMLElement>('[data-tree-path]')?.dataset.treePath
    const row = rows.find(r => r.path === path)
    const handlers = {
      projects, read: tree.read, onOpen, actions, onNewFolder: startMaking, onRename: setEditing, onReload: tree.reload,
    }
    if (!row) return treeMenu(root, homePath, null, homePath, handlers)
    onPick(row.path)
    const folder = isFolder(row.entry) ? row.path : parent(row.path) ?? root
    return treeMenu(root, folder, row, homePath, handlers)
  })

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (editing || making || (e.target as HTMLElement).tagName === 'INPUT') return
    const at = rows.findIndex(r => r.path === picked)
    const row = rows[at]
    const go = (i: number) => {
      const next = rows[Math.max(0, Math.min(rows.length - 1, i))]
      if (next) onPick(next.path)
    }
    if (e.key === 'ArrowDown') go(at + 1)
    else if (e.key === 'ArrowUp') go(at < 0 ? rows.length - 1 : at - 1)
    else if (e.key === 'ArrowRight' && row && isFolder(row.entry)) tree.unfold(row.path, true)
    else if (e.key === 'ArrowLeft' && row) {
      if (isFolder(row.entry) && isOpen(row.path)) tree.unfold(row.path, false)
      else { const up = parent(row.path); if (up && up !== root) onPick(up) }
    } else if (e.key === 'Enter' && row) activate(row, 'keep')
    else return
    e.preventDefault()
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col" data-file-tree>
      <Head filterRef={filterRef} typed={typed} onTyped={setTyped} onUpload={onUpload} onCollapse={() => { tree.foldAll(); setTyped('') }}
        menu={(
          <>
            <MenuItem onClick={onPaste} hint={HINT.paste()}>{t('Paste')}</MenuItem>
            <MenuItem onClick={tree.reload} hint={HINT.reload()}>{t('Reload the files')}</MenuItem>
            <MenuSeparator />
            <MenuCheckboxItem checked={showHidden} onCheckedChange={v => onShowHidden(Boolean(v))}
              hint={t('Also show names that start with a dot: settings and system files')}>{t('Hidden files')}</MenuCheckboxItem>
          </>
        )} />
      {root !== '/' ? (
        <p className="flex px-3 pt-1.5 font-mono text-2xs text-muted-foreground">
          <FullText text={root} />
        </p>
      ) : null}
      <div ref={box} role="tree" aria-label={t('Files of the machine')} tabIndex={0} onKeyDown={onKeyDown}
        className="min-h-0 flex-1 overflow-auto p-1 [scrollbar-gutter:stable] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring">
        <TreeRows root={root} rows={rows} read={tree.read} picked={picked} revealSeq={revealSeq} isOpen={isOpen} filtered={filter !== null}
          editing={editing} making={making}
          onActivate={activate} onRetry={tree.load}
          onRenamed={(path, to) => {
            setEditing(null)
            if (to && to !== nameOf(path)) actions.rename(path, to)
          }}
          onMade={name => {
            const folder = making
            setMaking(null)
            if (folder && name) actions.make(folder, name)
          }} />
        {filter && filter.show.size === 0 ? (
          <p className="px-2 py-1 text-xs text-muted-foreground">{t('Nothing in the open folders.')}</p>
        ) : null}
      </div>
    </div>
  )
}

/** Context menu items for a tree row (or empty space under `root`). */
function treeMenu(root: string, folder: string, row: Row | null, homePath: string, handlers: {
  projects: readonly string[]
  read: ReadonlyMap<string, Read>
  onOpen: (path: string, mode: OpenMode) => void
  actions: TreeActions
  onNewFolder: (folder: string) => void
  onRename: (path: string) => void
  onReload: () => void
}): MenuEntry[] {
  const entry = row?.entry
  const canMutate = Boolean(row && entry && canChangeEntry(row.path, homePath, handlers.projects, handlers.read))
  const canSync = Boolean(row && entry?.kind === 'folder' && handlers.actions.sync
    && canSyncFolder(row.path, homePath, handlers.projects, handlers.read))
  // `folder` is a folder row's own path, a file row's folder.
  return tidy([
    ...(row && entry?.kind === 'file' ? [{ label: t('Open'), run: () => handlers.onOpen(row.path, 'keep'),
      hint: t('Keep it open in a tab; one click only previews it') }, 'sep' as const] : []),
    { label: t('Add files from this computer…'), run: () => handlers.actions.upload(folder), hint: HINT.upload() },
    ...(row && entry && entry.kind !== 'other'
      ? [{ label: t('Copy to this computer…'), run: () => handlers.actions.download(parent(row.path) ?? root, entry),
        hint: HINT.download() }] : []),
    { label: t('Paste'), run: () => handlers.actions.paste(folder), hint: HINT.paste() },
    { label: t('New folder'), run: () => handlers.onNewFolder(folder) },
    'sep',
    ...(canSync && row ? [{ label: t('Sync with this computer…'), run: () => handlers.actions.sync?.(row.path),
      hint: t('Keep a folder on this computer in step with this one; it becomes a project') }] : []),
    'sep',
    ...(canMutate && row && entry ? [
      { label: t('Rename'), run: () => handlers.onRename(row.path) },
      { label: t('Delete…'), danger: true, run: () => handlers.actions.remove(row.path, entry),
        hint: t('Remove it from the machine for good, with all that is inside') }] : []),
    'sep',
    { label: t('Reload the files'), run: handlers.onReload, hint: HINT.reload() },
  ])
}

/** Hover hints of the file actions offered in more than one place. */
const HINT = {
  download: () => t('A one-time copy; a folder comes as one .tar file'),
  upload: () => t('They go into this folder; asks before replacing a file of the same name'),
  paste: () => t('Put files or a picture you copied on this computer into this folder'),
  reload: () => t('Read the folders again to show changes made in the machine'),
}

/** The row over the tree: the filter, upload, «collapse all» and «⋯». */
function Head({ filterRef, typed, onTyped, onUpload, onCollapse, menu }: {
  filterRef?: RefObject<HTMLInputElement | null>
  typed: string
  onTyped: (text: string) => void
  onUpload: () => void
  onCollapse: () => void
  menu: ReactNode
}) {
  return (
    <div className="flex h-9 shrink-0 items-center gap-0.5 border-b border-border/60 ps-2 pe-1">
      <SearchIcon aria-hidden className="size-3.5 shrink-0 text-muted-foreground" />
      <div className="relative flex min-w-0 flex-1 items-center">
        <Input ref={filterRef} variant="bare" size="compact" className="min-w-0 flex-1" value={typed} spellCheck={false}
          onChange={e => onTyped(e.currentTarget.value)}
          onKeyDown={e => { if (e.key === 'Escape' && typed) { e.preventDefault(); onTyped('') } }}
          aria-label={t('File filter')} placeholder={t('Filter')} />
        <ShortcutHint action="files.show" placement="overlay-right" />
      </div>
      <IconButton label={t('Add files from this computer…')} hint={HINT.upload()} onClick={onUpload}><UploadIcon aria-hidden /></IconButton>
      <IconButton label={t('Collapse all folders')} hint={t('Close every open folder and clear the filter')} onClick={onCollapse}>
        <ChevronsDownUpIcon aria-hidden />
      </IconButton>
      <Menu>
        <MenuTrigger render={<IconButton label={t('More for the tree')} hint={t('Paste, reload, show hidden files')} />}>
          <EllipsisIcon aria-hidden />
        </MenuTrigger>
        <MenuPopup align="end" className="min-w-56">{menu}</MenuPopup>
      </Menu>
    </div>
  )
}
