/* In-app directory picker for adding projects: path bar with live filtering,
   quick-root pills, clickable breadcrumbs, and a fixed-height recessed
   directory list with git repo badges and full keyboard navigation. */
import { useEffect, useEffectEvent, useId, useMemo, useRef, useState, type KeyboardEvent } from 'react'
import { ArrowUpIcon, ChevronRightIcon, EyeIcon, EyeOffIcon, FolderIcon, FolderOpenIcon } from 'lucide-react'

import { api, errorMessage, type HostDirEntry, type HostDirListing, type QuickRoot } from '~/shared/api'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { desktopPlatform } from '~/shared/lib/platform'
import { Badge } from '~/shared/ui/badge'
import { Button, IconButton, InlineButton } from '~/shared/ui/button'
import { Input } from '~/shared/ui/input'
import { rowState } from '~/shared/ui/list-row'
import { ScrollArea } from '~/shared/ui/scroll-area'
import { RowsSkeleton } from '~/shared/ui/skeleton'
import { VisibleText } from '~/shared/ui/visible-text'

import {
  buildBreadcrumbs, extractFilterQuery, filterEntries, isNavigablePathInput, shortenHomePath, type Breadcrumb,
} from './directory-picker-model'

/** Skeleton rows shown during the first directory listing load. */
const SKELETON_ROWS = 5

export type DirectorySelection = { path: string; displayPath: string }

type BrowseRequest = { path: string | null; hidden: boolean; seq: number; explicit: boolean }
type BrowseResult = { listing: HostDirListing | null; error: string; seq: number }

function useDirectoryBrowser(open: boolean, externalPath: string | null, onSelect: (s: DirectorySelection | null) => void) {
  const [request, setRequest] = useState<BrowseRequest>({ path: null, hidden: false, seq: 1, explicit: false })
  const [result, setResult] = useState<BrowseResult>({ listing: null, error: '', seq: 0 })
  const [inputValue, setInputValue] = useState('')
  const [selectedEntryPath, setSelectedEntryPath] = useState<string | null>(null)
  const [wasOpen, setWasOpen] = useState(false)
  const [seenExternal, setSeenExternal] = useState<string | null>(null)

  if (open !== wasOpen) {
    setWasOpen(open)
    if (open) {
      setRequest(prev => ({ path: null, hidden: false, seq: prev.seq + 1, explicit: false }))
      setResult({ listing: null, error: '', seq: 0 })
      setInputValue('')
      setSelectedEntryPath(null)
    }
  }
  if (externalPath !== seenExternal) {
    setSeenExternal(externalPath)
    if (open && externalPath) {
      setRequest(prev => ({ path: externalPath, hidden: prev.hidden, seq: prev.seq + 1, explicit: true }))
    }
  }

  const emitSelect = useEffectEvent(onSelect)

  useEffect(() => {
    if (!open) return
    let cancelled = false
    api.listHostDirs(request.path, request.hidden).then(next => {
      if (cancelled) return
      setResult({ listing: next, error: '', seq: request.seq })
      setInputValue(next.displayCurrent)
      setSelectedEntryPath(null)
      const isRootDir = next.current === next.home || next.current === '/'
      const shouldAutoSelect = !isRootDir && (request.explicit || next.isGitRepo === true)
      emitSelect(shouldAutoSelect ? { path: next.current, displayPath: next.displayCurrent } : null)
    }, (e: unknown) => {
      if (cancelled) return
      setResult(prev => ({ listing: prev.listing, error: errorMessage(e), seq: request.seq }))
      emitSelect(null)
    })
    return () => { cancelled = true }
  }, [open, request])

  const listing = result.listing
  const loading = result.seq !== request.seq
  const filterQuery = useMemo(() => extractFilterQuery(inputValue, listing), [inputValue, listing])
  const visibleEntries = useMemo(
    () => filterEntries(listing?.entries ?? [], filterQuery),
    [listing?.entries, filterQuery],
  )
  const breadcrumbs = useMemo(
    () => (listing ? buildBreadcrumbs(listing.current, listing.home) : []),
    [listing],
  )

  const setInput = (value: string) => {
    setInputValue(value)
    setSelectedEntryPath(null)
  }
  const loadDir = (targetPath: string | null, hidden = request.hidden, explicit = true) => {
    setRequest(prev => ({ path: targetPath, hidden, seq: prev.seq + 1, explicit }))
  }
  const selectEntry = (entry: HostDirEntry) => {
    setSelectedEntryPath(entry.path)
    onSelect({ path: entry.path, displayPath: shortenHomePath(entry.path, listing?.home ?? null) })
  }
  const goUp = () => {
    if (listing?.parent) loadDir(listing.parent)
  }
  const toggleHidden = () => {
    loadDir(listing?.current ?? request.path, !request.hidden, request.explicit)
  }
  const moveSelection = (delta: 1 | -1) => {
    if (visibleEntries.length === 0) return
    const idx = visibleEntries.findIndex(e => e.path === selectedEntryPath)
    const nextIdx = idx < 0
      ? (delta > 0 ? 0 : visibleEntries.length - 1)
      : Math.max(0, Math.min(visibleEntries.length - 1, idx + delta))
    selectEntry(visibleEntries[nextIdx])
  }

  return {
    listing, loading, error: result.error, showHidden: request.hidden, inputValue, setInput,
    selectedEntryPath, filterQuery, visibleEntries, breadcrumbs, loadDir, selectEntry, goUp, toggleHidden, moveSelection,
  }
}

export function DirectoryPicker({ open, externalPath, onSelect, onPickFinder, finderBusy = false }: {
  open: boolean
  /** Path chosen via the native Finder fallback; jumps the browser there. */
  externalPath: string | null
  onSelect: (selection: DirectorySelection | null) => void
  onPickFinder: () => void
  finderBusy?: boolean
}) {
  const listId = useId()
  const b = useDirectoryBrowser(open, externalPath, onSelect)
  const highlighted = b.visibleEntries.find(e => e.path === b.selectedEntryPath) ?? null
  const activeId = highlighted ? `${listId}-${b.visibleEntries.indexOf(highlighted)}` : undefined

  const onInputKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'ArrowDown') { e.preventDefault(); b.moveSelection(1); return }
    if (e.key === 'ArrowUp') { e.preventDefault(); b.moveSelection(-1); return }
    if (e.key === 'ArrowRight' && highlighted) {
      const atEnd = e.currentTarget.selectionStart === b.inputValue.length && e.currentTarget.selectionEnd === b.inputValue.length
      if (atEnd) {
        e.preventDefault()
        b.loadDir(highlighted.path)
      }
      return
    }
    if ((e.key === 'ArrowLeft' || e.key === 'Backspace') && b.inputValue === '') {
      e.preventDefault()
      b.goUp()
      return
    }
    if (e.key === 'Enter') {
      e.preventDefault()
      if (highlighted) {
        b.loadDir(highlighted.path)
      } else if (b.filterQuery && b.visibleEntries.length > 0) {
        const needle = b.filterQuery.toLowerCase()
        const target = b.visibleEntries.find(entry => entry.name.toLowerCase() === needle) ?? b.visibleEntries[0]
        b.loadDir(target.path)
      } else if (isNavigablePathInput(b.inputValue, b.listing)) {
        b.loadDir(b.inputValue.trim())
      }
    }
  }

  const onListKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key === 'ArrowDown') { e.preventDefault(); b.moveSelection(1) }
    else if (e.key === 'ArrowUp') { e.preventDefault(); b.moveSelection(-1) }
    else if ((e.key === 'ArrowRight' || e.key === 'Enter') && highlighted) {
      e.preventDefault()
      b.loadDir(highlighted.path)
    } else if (e.key === 'ArrowLeft' || e.key === 'Backspace') {
      e.preventDefault()
      b.goUp()
    }
  }

  return (
    <div className="flex flex-col gap-2">
      <PathBar listId={listId} activeId={activeId} value={b.inputValue}
        canGoUp={Boolean(b.listing?.parent) && !b.loading} showHidden={b.showHidden} finderBusy={finderBusy}
        onChange={b.setInput} onKeyDown={onInputKeyDown} onUp={b.goUp}
        onToggleHidden={b.toggleHidden} onPickFinder={onPickFinder} />
      {b.listing && b.listing.quickRoots.length > 0 ? (
        <QuickRootsBar roots={b.listing.quickRoots} current={b.listing.current} onNavigate={path => b.loadDir(path)} />
      ) : null}
      {b.breadcrumbs.length > 0 ? (
        <BreadcrumbsBar crumbs={b.breadcrumbs} onNavigate={path => b.loadDir(path)} />
      ) : null}
      <div className="flex h-56 flex-col overflow-hidden rounded-md border border-input bg-field [--accent:var(--popup-accent)]">
        <ScrollArea className="h-full">
          <div id={listId} role="listbox" tabIndex={0} aria-label={t('Folders')} aria-activedescendant={activeId}
            onKeyDown={onListKeyDown}
            className="flex min-h-full flex-col p-1 outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring">
            <DirectoryBody listId={listId} listing={b.listing} loading={b.loading} error={b.error}
              filterQuery={b.filterQuery} entries={b.visibleEntries} selectedPath={b.selectedEntryPath}
              onSelect={b.selectEntry} onOpen={path => b.loadDir(path)}
              onRetry={() => b.loadDir(b.listing?.current ?? null, b.showHidden, b.listing !== null)} />
          </div>
        </ScrollArea>
      </div>
    </div>
  )
}

function PathBar({
  listId, activeId, value, canGoUp, showHidden, finderBusy, onChange, onKeyDown, onUp, onToggleHidden, onPickFinder,
}: {
  listId: string
  activeId?: string
  value: string
  canGoUp: boolean
  showHidden: boolean
  finderBusy: boolean
  onChange: (value: string) => void
  onKeyDown: (e: KeyboardEvent<HTMLInputElement>) => void
  onUp: () => void
  onToggleHidden: () => void
  onPickFinder: () => void
}) {
  const platform = desktopPlatform()
  const placeholder = platform === 'windows' ? '%USERPROFILE%\\Code' : '~/Code'
  const pickLabel = platform === 'windows'
    ? t('Choose in File Explorer…')
    : platform === 'linux'
      ? t('Choose in file manager…')
      : t('Choose in Finder…')
  return (
    <div className="flex items-center gap-1.5">
      <Input size="compact" font="mono" autoFocus spellCheck={false} aria-label={t('Folder path or filter')}
        aria-controls={listId} aria-activedescendant={activeId} placeholder={placeholder} value={value}
        onChange={e => onChange(e.currentTarget.value)} onKeyDown={onKeyDown} className="min-w-0 flex-1" />
      <IconButton size="icon-sm" variant="outline" label={t('Parent folder')} disabled={!canGoUp} onClick={onUp}>
        <ArrowUpIcon aria-hidden />
      </IconButton>
      <IconButton size="icon-sm" variant={showHidden ? 'secondary' : 'outline'} aria-pressed={showHidden}
        label={showHidden ? t('Hide hidden folders') : t('Show hidden folders')} onClick={onToggleHidden}>
        {showHidden ? <EyeOffIcon aria-hidden /> : <EyeIcon aria-hidden />}
      </IconButton>
      <IconButton size="icon-sm" variant="outline" label={pickLabel} disabled={finderBusy} onClick={onPickFinder}>
        <FolderOpenIcon aria-hidden />
      </IconButton>
    </div>
  )
}

function QuickRootsBar({ roots, current, onNavigate }: {
  roots: readonly QuickRoot[]
  current: string
  onNavigate: (path: string) => void
}) {
  return (
    <div role="group" aria-label={t('Quick folders')} className="flex flex-wrap items-center gap-1">
      {roots.map(root => (
        <Button
          key={root.path}
          size="xs"
          variant={current === root.path ? 'secondary' : 'surface'}
          onClick={() => onNavigate(root.path)}
        >
          <span className="font-mono">{root.label}</span>
        </Button>
      ))}
    </div>
  )
}

function BreadcrumbsBar({ crumbs, onNavigate }: {
  crumbs: readonly Breadcrumb[]
  onNavigate: (path: string) => void
}) {
  return (
    <nav aria-label={t('Path breadcrumbs')} className="flex items-center gap-0.5 overflow-x-auto text-xs text-muted-foreground">
      {crumbs.map((crumb, index) => (
        <span key={crumb.path} className="flex shrink-0 items-center gap-0.5">
          {index > 0 ? <ChevronRightIcon aria-hidden className="size-3 shrink-0 text-placeholder" /> : null}
          <InlineButton tone={index === crumbs.length - 1 ? 'default' : 'muted'} onClick={() => onNavigate(crumb.path)}>
            <span className="font-mono text-xs"><VisibleText text={crumb.label} /></span>
          </InlineButton>
        </span>
      ))}
    </nav>
  )
}

function DirectoryBody({
  listId, listing, loading, error, filterQuery, entries, selectedPath, onSelect, onOpen, onRetry,
}: {
  listId: string
  listing: HostDirListing | null
  loading: boolean
  error: string
  filterQuery: string
  entries: readonly HostDirEntry[]
  selectedPath: string | null
  onSelect: (entry: HostDirEntry) => void
  onOpen: (path: string) => void
  onRetry: () => void
}) {
  if (error) {
    return (
      <div className="flex flex-1 flex-col items-center justify-center gap-2 px-4 py-6 text-center">
        <p className="text-xs text-destructive-foreground">{error}</p>
        <Button size="xs" variant="outline" onClick={onRetry}>{t('Retry')}</Button>
      </div>
    )
  }
  if (!listing && loading) {
    return (
      <div className="p-2">
        <RowsSkeleton rows={SKELETON_ROWS} label={t('Loading folders')} />
      </div>
    )
  }
  if (entries.length === 0) {
    return (
      <div className="flex flex-1 items-center justify-center px-4 py-6 text-center text-xs text-muted-foreground">
        {filterQuery ? t('No folders match «{query}».', { query: filterQuery }) : t('No subfolders here.')}
      </div>
    )
  }
  return (
    <>
      {entries.map((entry, index) => (
        <DirectoryRow
          key={entry.path}
          id={`${listId}-${index}`}
          entry={entry}
          selected={selectedPath === entry.path}
          onSelect={() => onSelect(entry)}
          onOpen={() => onOpen(entry.path)}
        />
      ))}
      {listing?.truncated ? (
        <p className="px-2 py-1.5 text-2xs text-muted-foreground">
          {t('Showing the first 500 folders. Type a path above to open another.')}
        </p>
      ) : null}
    </>
  )
}

function DirectoryRow({ id, entry, selected, onSelect, onOpen }: {
  id: string
  entry: HostDirEntry
  selected: boolean
  onSelect: () => void
  onOpen: () => void
}) {
  const ref = useRef<HTMLDivElement | null>(null)
  useEffect(() => {
    if (selected) ref.current?.scrollIntoView({ block: 'nearest' })
  }, [selected])
  const hidden = entry.name.startsWith('.')
  return (
    <div
      ref={ref}
      id={id}
      role="option"
      aria-selected={selected}
      onClick={onSelect}
      onDoubleClick={onOpen}
      className={cn(
        'flex h-7 min-w-0 cursor-pointer items-center gap-1.5 rounded-sm px-2 text-xs',
        rowState(selected),
        hidden && !selected ? 'text-muted-foreground' : 'text-foreground',
      )}
    >
      <FolderIcon aria-hidden className="size-3.5 shrink-0 text-muted-foreground" />
      <span className="min-w-0 flex-1 truncate"><VisibleText text={entry.name} /></span>
      {entry.isGitRepo ? <Badge size="sm" variant="outline"><span className="font-mono">git</span></Badge> : null}
      <IconButton
        size="icon-micro"
        label={t('Open {name}', { name: entry.name })}
        onClick={e => { e.stopPropagation(); onOpen() }}
      >
        <ChevronRightIcon aria-hidden />
      </IconButton>
    </div>
  )
}
