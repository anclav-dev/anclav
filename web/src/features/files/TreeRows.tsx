/* The tree's rows (veil's `FileTree` rows): 24 px, indented 12 px a level, a
   folder's chevron turning as it unfolds, its icon open or closed, a file's
   by its kind, a link's and an odd entry's of their own; dot names greyed.
   A folder being read shows the skeleton of a few rows, one that could not
   be its reason and «Retry»; a folder of more entries than the core lists
   says how many are left out. A name being changed, or a new folder's, is
   edited in its row. Long folders mount only the rows near the view. */
import { useEffect, useRef, type ReactNode } from 'react'
import { ChevronRightIcon, FileQuestionIcon, FileSymlinkIcon, FolderIcon, FolderOpenIcon, FolderPlusIcon, FolderSymlinkIcon } from 'lucide-react'

import type { FileEntry } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { isHiddenName } from '~/shared/lib/file-kind'
import { Button } from '~/shared/ui/button'
import { FileGlyph } from '~/shared/ui/file-glyph'
import { rowState } from '~/shared/ui/list-row'
import { NearView } from '~/shared/ui/near-view'
import { RenameField } from '~/shared/ui/rename-field'
import { Skeleton } from '~/shared/ui/skeleton'
import { VisibleText } from '~/shared/ui/visible-text'

import { isFolder, type OpenMode, type Read, type Row } from './tree-model'

/** A row's height (`h-6`), for the space of rows far from view. */
const ROW_PX = 24
/** Rows mounted together, only near the view. */
const PAGE = 200

const pad = (depth: number) => ({ paddingInlineStart: `${8 + depth * 12}px` })

export function TreeRows({ root, rows, read, picked, revealSeq = 0, isOpen, filtered, editing, making, onActivate, onRetry, onRenamed, onMade }: {
  root: string
  /** Every row shown, in order. */
  rows: Row[]
  read: ReadonlyMap<string, Read>
  picked: string | null
  /** Incremented when the picked row is explicitly revealed from a file pane. */
  revealSeq?: number
  isOpen: (path: string) => boolean
  /** A filter is on: an empty folder says nothing. */
  filtered: boolean
  editing: string | null
  making: string | null
  onActivate: (row: Row, mode: OpenMode) => void
  onRetry: (folder: string) => void
  onRenamed: (path: string, to: string | null) => void
  onMade: (name: string | null) => void
}) {
  // A folder's rows: those of `rows` one level under it, in their order.
  const byFolder = new Map<string, Row[]>()
  for (const row of rows) {
    const folder = row.path.slice(0, row.path.lastIndexOf('/')) || '/'
    byFolder.set(folder, [...(byFolder.get(folder) ?? []), row])
  }

  const folder = (path: string, depth: number): ReactNode => {
    const got = read.get(path)
    const newFolder = making === path ? (
      <div className="flex h-6 items-center gap-1.5 pe-2" style={pad(depth)}>
        <span aria-hidden className="size-3 shrink-0" />
        <FolderPlusIcon aria-hidden className="size-3.5 shrink-0 text-muted-foreground" />
        <RenameField initial={t('New folder')} label={t('Name of the new folder')} size="sm" blur="cancel"
          onCommit={name => onMade(name || null)} onCancel={() => onMade(null)} className="min-w-0 flex-1" />
      </div>
    ) : null
    if (!got) {
      return (
        <div role="status" aria-busy aria-label={t('Loading the folder')} className="flex flex-col">
          {['w-28', 'w-36', 'w-24'].map(w => (
            <div key={w} className="flex h-6 items-center gap-2" style={pad(depth)}>
              <Skeleton className="size-3.5 shrink-0" /><Skeleton className={cn('h-2.5', w)} />
            </div>
          ))}
        </div>
      )
    }
    if ('error' in got) {
      return (
        <div className="flex items-center gap-2 py-1 text-xs" style={pad(depth)}>
          <span className="min-w-0 truncate text-muted-foreground">{got.error}</span>
          <Button size="xs" variant="outline" onClick={() => onRetry(path)}>{t('Retry')}</Button>
        </div>
      )
    }
    const kids = byFolder.get(path) ?? []
    return (
      <>
        {newFolder}
        {kids.length === 0 && !newFolder && !filtered ? (
          <p className="py-1 text-xs text-muted-foreground" style={pad(depth)}>{t('Empty')}</p>
        ) : null}
        {pages(kids).map((page, i) => (
          <NearView key={i} estimate={page.length * ROW_PX}>
            {page.map(row => (
              <div key={row.path} role="none">
                {editing === row.path ? (
                  <div className="flex h-6 items-center gap-1.5 pe-2" style={pad(depth)}>
                    <span aria-hidden className="size-3 shrink-0" />
                    <EntryIcon entry={row.entry} open={false} />
                    <RenameField initial={row.entry.name} label={t('New name')} size="sm" blur="cancel"
                      onCommit={to => onRenamed(row.path, to || null)} onCancel={() => onRenamed(row.path, null)}
                      className="min-w-0 flex-1" />
                  </div>
                ) : (
                  <TreeRow row={row} picked={picked === row.path} revealSeq={revealSeq} open={isOpen(row.path)} onActivate={onActivate} />
                )}
                {isFolder(row.entry) && isOpen(row.path) ? folder(row.path, depth + 1) : null}
              </div>
            ))}
          </NearView>
        ))}
        {(got.more > 0 || got.unnamed > 0) && !filtered ? (
          <p className="py-1 text-xs text-muted-foreground" style={pad(depth)}>
            {[
              got.more > 0 ? tn(got.more, { one: '{n} more entry is not listed', other: '{n} more entries are not listed' }) : '',
              got.unnamed > 0 ? tn(got.unnamed, { one: '{n} entry has a name that is not text', other: '{n} entries have names that are not text' }) : '',
            ].filter(Boolean).join(' · ')}
          </p>
        ) : null}
      </>
    )
  }
  return <>{folder(root, 0)}</>
}

function TreeRow({ row, picked, revealSeq, open, onActivate }: {
  row: Row
  picked: boolean
  revealSeq: number
  open: boolean
  onActivate: (row: Row, mode: OpenMode) => void
}) {
  const { entry } = row
  const folder = isFolder(entry)
  const ref = useRef<HTMLDivElement | null>(null)
  // A row picked by the keys (or revealed from a file) comes into view.
  useEffect(() => { if (picked) ref.current?.scrollIntoView({ block: 'nearest' }) }, [picked, revealSeq])
  return (
    // A tree row keeps its own markup (docs/DESIGN.md §1): the tree takes the
    // keys and the focus ring.
    <div role="treeitem" aria-selected={picked} aria-expanded={folder ? open : undefined} data-tree-path={row.path}
      ref={ref}
      onClick={e => onActivate(row, e.metaKey || e.ctrlKey ? 'group' : 'preview')}
      onDoubleClick={() => { if (entry.kind === 'file') onActivate(row, 'keep') }}
      onMouseDown={e => { if (e.button === 1) e.preventDefault() }}
      onAuxClick={e => { if (e.button === 1 && entry.kind === 'file') { e.preventDefault(); onActivate(row, 'keep') } }}
      className={cn('flex h-6 min-w-0 cursor-pointer items-center gap-1.5 rounded-sm pe-2 text-xs', rowState(picked),
        isHiddenName(entry.name) && !picked ? 'text-muted-foreground' : 'text-foreground')}
      style={pad(row.depth)}>
      {folder ? (
        <ChevronRightIcon aria-hidden className={cn('size-3 shrink-0 text-muted-foreground transition-transform duration-hover ease-out', open && 'rotate-90')} />
      ) : <span aria-hidden className="size-3 shrink-0" />}
      <EntryIcon entry={entry} open={open} />
      <span className="min-w-0 flex-1 truncate"><VisibleText text={entry.name} /></span>
    </div>
  )
}

function EntryIcon({ entry, open }: { entry: FileEntry; open: boolean }) {
  const quiet = 'size-3.5 shrink-0 text-muted-foreground'
  if (entry.kind === 'folder') {
    if (entry.link) return <FolderSymlinkIcon aria-hidden className={quiet} />
    return open ? <FolderOpenIcon aria-hidden className={quiet} /> : <FolderIcon aria-hidden className={quiet} />
  }
  if (entry.kind === 'other') return <FileQuestionIcon aria-hidden className={quiet} />
  return entry.link ? <FileSymlinkIcon aria-hidden className={quiet} /> : <FileGlyph name={entry.name} />
}

function pages(list: Row[]): Row[][] {
  const out: Row[][] = []
  for (let i = 0; i < list.length; i += PAGE) out.push(list.slice(i, i + PAGE))
  return out
}
