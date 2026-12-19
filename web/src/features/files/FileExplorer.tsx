/* Per-profile file explorer for the right panel (docs/DESIGN.md §17):
   hosts `FileTree` (filter, upload, collapse all, «⋯» menu) rooted at `/`,
   active transfers at the bottom (`TransferRows`), and delete/replace
   confirmations. Tree state (open folders, selected row) is kept per profile
   while the app runs; files open into flat Work Area tabs via `onOpenFile`,
   and renames/deletes notify `onFileMoved`. */
import { useCallback, useEffect, useEffectEvent, useRef, useState } from 'react'
import { FolderIcon } from 'lucide-react'

import {
  api, isDesktopCore, type ClipboardFallbackFile, type FileEntry, type FileRoot, type ProfileState,
} from '~/shared/api'
import { t } from '~/shared/i18n'
import { useLoad } from '~/shared/lib/use-load'
import { InlineButton } from '~/shared/ui/button'
import { showError } from '~/shared/ui/error-toast'
import { RowsSkeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { StartButton } from '~/shared/ui/start-button'
import { VisibleText } from '~/shared/ui/visible-text'

import { canHandleFilesPaste, extractBrowserClipboardFiles, isPasteShortcut } from './clipboard-paste'
import { Confirmations } from './Confirmations'
import { explorerMemory, keepExplorerMemory } from './explorer-memory'
import { FileTree, type TreeActions } from './FileTree'
import { ROOT, join, names, parent } from './paths'
import { TransferRows } from './TransferRows'
import { useTransfers } from './transfers'
import { foldersTo, isFolder, within, type OpenMode } from './tree-model'
import { useTree } from './useTree'
import { useShowHidden } from './view-prefs'

export type ExplorerReveal = { path: string; seq: number }

export type FileExplorerProps = {
  profileId: string
  /** `undefined` while the profile's state is still loading. */
  running: boolean | undefined
  /** Live profile state so `starting`/`stopping` transitions show a calm loading state. */
  state?: ProfileState
  onStart: () => void
  onOpenFile: (path: string, mode: OpenMode) => void
  onFileMoved: (from: string, to: string | null) => void
  reveal?: ExplorerReveal | null
  onRevealed?: () => void
  focusFilter?: number
  onFilterFocused?: () => void
  /** «Sync with this computer» for a folder: `moved` hears where it is then. */
  onSyncFolder?: (path: string, moved: (to: string) => void) => void
  /** The profile's projects' names: their folders are not offered to sync. */
  projects?: readonly string[]
}

export function FileExplorer(props: FileExplorerProps) {
  const { profileId, running, state, onStart, focusFilter, onFilterFocused } = props
  const transitioning = state === 'starting' || state === 'stopping'
  const dropFocus = useEffectEvent(() => { onFilterFocused?.() })
  useEffect(() => {
    if (running === false && !transitioning && focusFilter) dropFocus()
  }, [running, transitioning, focusFilter])

  if (running === undefined) return <div className="p-3"><RowsSkeleton rows={6} label={t('Loading the files')} /></div>
  if (transitioning) {
    return (
      <div
        role="status"
        aria-busy="true"
        className="flex min-h-0 flex-1 flex-col items-center justify-center gap-2 px-4 text-center text-xs text-muted-foreground"
      >
        <Spinner className="size-4" />
        <span>{state === 'starting' ? t('Starting…') : t('Stopping')}</span>
      </div>
    )
  }
  if (!running) {
    return (
      <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-2.5 px-4 text-center">
        <FolderIcon aria-hidden className="size-5 text-muted-foreground" />
        <p className="text-xs text-muted-foreground">{t('Machine is stopped')}</p>
        <StartButton size="xs" variant="outline" onClick={onStart} />
      </div>
    )
  }
  return <Rooted key={profileId} {...props} />
}

const ROOT_KIND: FileRoot = 'root'
const NO_PROJECTS: readonly string[] = []

/** Resolves the profile's home directory (for protected-root guards) and
 *  anchors the explorer to `/`. */
function Rooted(props: FileExplorerProps) {
  const { profileId } = props
  const home = useLoad(() => api.filesHome(profileId), profileId)
  const homePath = home.state.status === 'ready' ? home.state.value : null

  if (home.state.status === 'error') {
    return (
      <div className="flex items-center gap-3 px-3 py-3 text-xs">
        <span className="text-muted-foreground"><VisibleText text={home.state.message} /></span>
        <InlineButton tone="muted" onClick={home.reload}>{t('Retry')}</InlineButton>
      </div>
    )
  }
  if (!homePath) return <div className="p-3"><RowsSkeleton rows={6} label={t('Loading the files')} /></div>
  return <Workspace key={profileId} {...props} homePath={homePath} root={ROOT} rootKind={ROOT_KIND} />
}

type WorkspaceProps = FileExplorerProps & {
  homePath: string
  root: string
  rootKind: FileRoot
}

function Workspace({
  profileId, homePath, root, rootKind, onOpenFile, onFileMoved, reveal, onRevealed, focusFilter, onFilterFocused,
  onSyncFolder, projects = NO_PROJECTS,
}: WorkspaceProps) {
  const [kept] = useState(() => explorerMemory(profileId))
  const sameRoot = kept.root === rootKind
  const [picked, setPicked] = useState<string | null>(() =>
    sameRoot && kept.picked && within(root, kept.picked) ? kept.picked : null,
  )
  const [revealSeq, setRevealSeq] = useState(0)
  const [removing, setRemoving] = useState<{ path: string; entry: FileEntry } | null>(null)
  const [showHidden, setShowHidden] = useShowHidden()
  const filterRef = useRef<HTMLInputElement | null>(null)
  const tree = useTree(profileId, root, rootKind, sameRoot ? kept.folders.filter(f => within(root, f)) : [])
  const loadFolder = tree.load
  const unfoldFolder = tree.unfold
  const unfoldPath = tree.unfoldAll
  const reloadFolder = useCallback((folder: string) => {
    if (!within(root, folder)) return
    unfoldPath(foldersTo(root, folder))
    if (folder !== root) unfoldFolder(folder, true)
    loadFolder(folder)
  }, [root, loadFolder, unfoldFolder, unfoldPath])
  const transfers = useTransfers(profileId, reloadFolder)

  if (reveal && within(root, reveal.path) && reveal.seq !== revealSeq) {
    setRevealSeq(reveal.seq)
    setPicked(reveal.path)
  }

  useEffect(() => {
    keepExplorerMemory(profileId, { folders: [...tree.open], picked, root: rootKind })
  }, [profileId, tree.open, picked, rootKind])

  const syncReveal = useEffectEvent((path: string) => {
    tree.unfoldAll(foldersTo(root, path))
    onRevealed?.()
  })
  useEffect(() => {
    if (reveal && within(root, reveal.path)) syncReveal(reveal.path)
  }, [reveal, root])

  const applyFocus = useEffectEvent(() => {
    filterRef.current?.focus()
    filterRef.current?.select()
    onFilterFocused?.()
  })
  useEffect(() => {
    if (focusFilter) applyFocus()
  }, [focusFilter])

  const entryOf = (path: string): FileEntry | null => {
    const got = tree.read.get(parent(path) ?? ROOT)
    return got && 'entries' in got ? got.entries.find(e => e.name === names(path).at(-1)) ?? null : null
  }
  const target = () => {
    const entry = picked ? entryOf(picked) : null
    return picked && entry ? (isFolder(entry) ? picked : parent(picked) ?? homePath) : homePath
  }
  const withFolderEntries = (folder: string, run: (entries: FileEntry[]) => void) => {
    const got = tree.read.get(folder)
    if (got && 'entries' in got) run(got.entries)
    else api.filesList(profileId, folder, rootKind).then(l => run(l.entries), showError)
  }
  const pasteInto = (folder: string, fallback?: ClipboardFallbackFile[]) => {
    withFolderEntries(folder, entries => transfers.paste(folder, entries, fallback))
  }
  useFilesPasteShortcut(fallback => pasteInto(target(), fallback))
  const done = (work: Promise<void>, then: () => void) => { work.then(then, showError) }
  const actions: TreeActions = {
    download: transfers.download,
    upload: folder => withFolderEntries(folder, entries => transfers.upload(folder, entries)),
    paste: folder => pasteInto(folder),
    rename: (path, to) => done(api.filesRename(profileId, path, to, rootKind), () => {
      const now = join(parent(path) ?? ROOT, to)
      tree.load(parent(path) ?? ROOT)
      onFileMoved(path, now)
      setPicked(now)
    }),
    make: (folder, name) => done(api.filesMakeFolder(profileId, folder, name, rootKind), () => {
      tree.load(folder)
      setPicked(join(folder, name))
    }),
    remove: (path, entry) => setRemoving({ path, entry }),
    sync: onSyncFolder ? path => onSyncFolder(path, to => {
      for (const folder of new Set([parent(path) ?? ROOT, parent(to) ?? ROOT])) tree.load(folder)
      if (to !== path) onFileMoved(path, to)
      setPicked(to)
    }) : undefined,
  }
  const remove = () => {
    const gone = removing
    setRemoving(null)
    if (!gone) return
    done(api.filesDelete(profileId, gone.path, rootKind), () => {
      tree.load(parent(gone.path) ?? ROOT)
      onFileMoved(gone.path, null)
      setPicked(null)
    })
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col animate-fade-in motion-reduce:animate-none">
      <FileTree homePath={homePath} projects={projects} root={root} tree={tree} showHidden={showHidden} picked={picked}
        revealSeq={revealSeq} filterRef={filterRef}
        onPick={setPicked} onOpen={onOpenFile} actions={actions}
        onUpload={() => actions.upload(target())}
        onPaste={() => actions.paste(target())}
        onShowHidden={setShowHidden} />
      <TransferRows transfers={transfers.list} onCancel={transfers.cancel} />
      <Confirmations removing={removing?.entry ?? null} pending={transfers.pending?.clashes ?? null}
        onRemoveClose={() => setRemoving(null)} onRemove={remove} onReplace={transfers.answer} />
    </div>
  )
}

/** Listens for ⌘V / paste events while the Files workspace is mounted and running,
 *  ignoring inputs, terminals, embedded browsers, file previews, and dialogs. */
function useFilesPasteShortcut(onPaste: (fallback?: ClipboardFallbackFile[]) => void) {
  const trigger = useEffectEvent(onPaste)
  useEffect(() => {
    let lastKeyAt = 0
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.repeat) return
      if (!isDesktopCore || !isPasteShortcut(e) || !canHandleFilesPaste(e.target)) return
      e.preventDefault()
      lastKeyAt = performance.now()
      trigger()
    }
    const onPasteEvent = (e: ClipboardEvent) => {
      if (!canHandleFilesPaste(e.target)) return
      if (isDesktopCore && performance.now() - lastKeyAt < 250) {
        e.preventDefault()
        return
      }
      e.preventDefault()
      const fallback = isDesktopCore ? undefined : extractBrowserClipboardFiles(e.clipboardData)
      trigger(fallback)
    }
    window.addEventListener('keydown', onKeyDown)
    window.addEventListener('paste', onPasteEvent)
    return () => {
      window.removeEventListener('keydown', onKeyDown)
      window.removeEventListener('paste', onPasteEvent)
    }
  }, [])
}
