/* Full `Explorer` workspace mode (`app/FilesWorkspace.tsx`):
   - Rendered below `ProfileTopBar` (and above `TerminalDrawer` when open).
   - Clean 2-column Carbon split: left 256 px `FileExplorer` (collapsible /
     stacked on narrow `<= 900px` windows) and right multi-tab `FilePane`
     viewer/editor with a calm minimal empty hint when no file is open yet.
   - Its bar over the files ends with the shared panel controls
     (`HeaderControls`, docs/DESIGN.md §17): «✕» at the far right goes back to
     the profile's page, the open files kept; Esc too, unless the focus is in
     a text field or the editor (`usePanelEscape` `leaveText`). */
import { Suspense, useMemo, useRef, useState } from 'react'
import { ChevronDownIcon, ChevronRightIcon, FileTextIcon, FolderTreeIcon } from 'lucide-react'

import { disambiguatedFolders, FileExplorer, FilePane } from '~/features/files'
import { SaveToComputerDialog, useProjects } from '~/features/profile'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { visibleText } from '~/shared/lib/hidden-chars'
import { refreshProfiles, useProfileState } from '~/shared/profiles-store'
import { startMachineWithCheck } from '~/shared/start-resources'
import { Button } from '~/shared/ui/button'
import { ClosableTab } from '~/shared/ui/closable-tab'
import { showError } from '~/shared/ui/error-toast'
import { FileGlyph } from '~/shared/ui/file-glyph'
import { HeaderControls } from '~/shared/ui/header-controls'
import { usePanelEscape } from '~/shared/ui/panel-escape'
import { RowsSkeleton } from '~/shared/ui/skeleton'
import { CodeLinesSkeleton } from '~/shared/ui/surface-skeletons'
import { VisibleText } from '~/shared/ui/visible-text'

import type { FilesWorkspaceState } from './workspace-mode-model'
import {
  clearFocusFiles, clearReveal, revealFile, usePendingFocusFiles, usePendingReveal, workspaces,
} from './workspace-mode-store'

const noop = () => {}

/** «Sync with this computer» from the file tree: the dialog that saves the
 *  folder as a project, then where the folder is in the machine. Offered once
 *  the profile's projects are known, so their own folders are never offered. */
function useSyncFolder(profile: string) {
  const [syncing, setSyncing] = useState<{ path: string; moved: (to: string) => void } | null>(null)
  const { projects, replace } = useProjects(profile)
  const names = useMemo(() => projects?.map(p => p.name), [projects])
  const dialog = (
    <SaveToComputerDialog profileId={profile} path={syncing?.path ?? null} onClose={() => setSyncing(null)}
      onSaved={(saved, name) => {
        replace(saved)
        refreshProfiles()
        if (syncing) syncing.moved(saved.find(p => p.name === name)?.guestPath ?? syncing.path)
      }} />
  )
  const start = (path: string, moved: (to: string) => void) => setSyncing({ path, moved })
  return { dialog, projects: names, start: names ? start : undefined }
}
const basenameOf = (path: string) => path.split('/').filter(Boolean).at(-1) ?? path

function FileTabsBar({
  profile, files, toolbarRef, onClose,
}: {
  profile: string
  files: FilesWorkspaceState
  toolbarRef: (el: HTMLDivElement | null) => void
  onClose: () => void
}) {
  const folderLabels = useMemo(
    () => disambiguatedFolders(files.tabs.map(f => f.path)),
    [files.tabs],
  )
  return (
    <div
      data-files-tabbar
      className="flex h-9 shrink-0 items-center justify-between gap-1 border-b border-border/60 bg-background pe-2"
    >
      <div
        role="tablist"
        aria-label={t('Open files')}
        className="flex h-full min-w-0 flex-1 items-stretch overflow-x-auto [scrollbar-width:none]"
      >
        {files.tabs.map(tab => {
          const name = basenameOf(tab.path)
          const folder = folderLabels.get(tab.path)
          const active = tab.path === files.activePath
          return (
            <ClosableTab
              key={tab.path}
              look="editor"
              active={active}
              data-file-tab={tab.path}
              title={visibleText(tab.path)}
              titleDetail={tab.preview ? t('Preview: the next file you click replaces it. Double-click to keep it') : undefined}
              closeLabel={t('Close “{name}”', { name })}
              onActivate={() => workspaces.activateFile(profile, tab.path)}
              onPin={tab.preview ? () => workspaces.pinFile(profile, tab.path) : undefined}
              onClose={() => workspaces.closeFile(profile, tab.path)}
            >
              <FileGlyph name={name} />
              <span className={cn('truncate', tab.preview && 'italic')}>
                <VisibleText text={name} />
              </span>
              {folder ? (
                <span className="truncate text-2xs text-muted-foreground">
                  <VisibleText text={folder} />
                </span>
              ) : null}
            </ClosableTab>
          )
        })}
      </div>
      <HeaderControls
        hintSide="bottom"
        divided={files.tabs.length > 0}
        closeLabel={t('Close Explorer')}
        closeHint={t('Back to the profile\'s page; open files stay open')}
        onClose={onClose}
      >
        {files.tabs.length > 0 ? <div ref={toolbarRef} className="flex shrink-0 items-center gap-0.5" /> : null}
      </HeaderControls>
    </div>
  )
}

export function FilesWorkspace({ profile, files }: {
  profile: string
  files: FilesWorkspaceState
}) {
  const state = useProfileState(profile)
  const reveal = usePendingReveal(profile)
  const focusFilter = usePendingFocusFiles(profile)
  const [toolbar, setToolbar] = useState<HTMLDivElement | null>(null)
  const [narrowTreeOpen, setNarrowTreeOpen] = useState(true)
  const sync = useSyncFolder(profile)
  const [seenSignal, setSeenSignal] = useState({ reveal: reveal?.seq ?? 0, filter: focusFilter })
  if ((reveal && reveal.seq !== seenSignal.reveal) || (focusFilter && focusFilter !== seenSignal.filter)) {
    setSeenSignal({
      reveal: reveal?.seq ?? seenSignal.reveal,
      filter: focusFilter || seenSignal.filter,
    })
    if (!narrowTreeOpen) setNarrowTreeOpen(true)
  }
  const running = state === 'running'
  const activeTab = files.activePath ? files.tabs.find(f => f.path === files.activePath) ?? null : null
  const onStart = () => { startMachineWithCheck(profile).catch(showError) }
  const rootRef = useRef<HTMLElement>(null)
  const close = () => workspaces.showHub(profile)
  usePanelEscape(rootRef, close, { leaveText: true })

  return (
    <section
      ref={rootRef}
      aria-label={t('Explorer')}
      data-files-workspace
      className="flex min-h-0 min-w-0 flex-1 overflow-hidden bg-background animate-enter motion-reduce:animate-none narrow:flex-col"
    >
      <div className="hidden h-8 shrink-0 items-center justify-between border-b border-border/60 bg-background px-2 narrow:flex">
        <Button
          size="xs"
          variant="ghost"
          aria-expanded={narrowTreeOpen}
          onClick={() => setNarrowTreeOpen(v => !v)}
        >
          {narrowTreeOpen ? <ChevronDownIcon aria-hidden /> : <ChevronRightIcon aria-hidden />}
          <FolderTreeIcon aria-hidden />
          <span>{t('Explorer')}</span>
        </Button>
      </div>
      <aside
        aria-label={t('Files of the machine')}
        data-files-tree-column
        className={cn(
          'flex min-h-0 w-64 shrink-0 flex-col border-r border-border/60 bg-background narrow:w-full narrow:border-r-0 narrow:border-b',
          narrowTreeOpen ? 'narrow:max-h-56' : 'narrow:hidden',
        )}
      >
        <Suspense fallback={<div className="p-3"><RowsSkeleton rows={6} label={t('Loading the files')} /></div>}>
          <FileExplorer
            profileId={profile}
            running={state === undefined ? undefined : running}
            state={state}
            onStart={onStart}
            onOpenFile={(path, mode) => workspaces.openFile(profile, path, mode)}
            onFileMoved={(from, to) => workspaces.moveFile(profile, from, to)}
            reveal={reveal}
            onRevealed={() => clearReveal(profile)}
            focusFilter={focusFilter}
            onFilterFocused={() => clearFocusFiles(profile)}
            onSyncFolder={sync.start}
            projects={sync.projects}
          />
        </Suspense>
        {sync.dialog}
      </aside>
      <div data-files-editor-column className="flex min-h-0 min-w-0 flex-1 flex-col bg-background">
        <FileTabsBar profile={profile} files={files} toolbarRef={setToolbar} onClose={close} />
        {activeTab ? (
          <Suspense fallback={<CodeLinesSkeleton withHeader lines={8} label={t('Loading the file')} />}>
            <FilePane
              key={activeTab.path}
              profileId={profile}
              path={activeTab.path}
              running={running}
              state={state}
              controls={{ focused: true, onFocus: noop, toolbar }}
              onStart={onStart}
              onReveal={() => revealFile(profile, activeTab.path)}
            />
          </Suspense>
        ) : (
          <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-2 px-6 text-center text-xs text-muted-foreground">
            <FileTextIcon aria-hidden className="size-5 text-muted-foreground" />
            <span>{t('Select a file to preview or edit')}</span>
          </div>
        )}
      </div>
    </section>
  )
}
