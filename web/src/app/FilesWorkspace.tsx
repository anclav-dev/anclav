/* Full `Files` workspace mode (`app/FilesWorkspace.tsx`):
   - Rendered below `ProfileTopBar` (and above `TerminalDrawer` when open).
   - Clean 2-column Carbon split: left 256 px `FileExplorer` (collapsible /
     stacked on narrow `<= 900px` windows) and right multi-tab `FilePane`
     viewer/editor with a calm minimal empty hint when no file is open yet. */
import { Suspense, useMemo, useState } from 'react'
import { ChevronDownIcon, ChevronRightIcon, FileTextIcon, FolderTreeIcon } from 'lucide-react'

import { disambiguatedFolders, FileExplorer, FilePane } from '~/features/files'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { visibleText } from '~/shared/lib/hidden-chars'
import { useProfileState } from '~/shared/profiles-store'
import { startMachineWithCheck } from '~/shared/start-resources'
import { Button } from '~/shared/ui/button'
import { ClosableTab } from '~/shared/ui/closable-tab'
import { showError } from '~/shared/ui/error-toast'
import { FileGlyph } from '~/shared/ui/file-glyph'
import { RowsSkeleton, Skeleton } from '~/shared/ui/skeleton'
import { VisibleText } from '~/shared/ui/visible-text'

import type { FilesWorkspaceState } from './workspace-mode-model'
import {
  clearFocusFiles, clearReveal, revealFile, usePendingFocusFiles, usePendingReveal, workspaces,
} from './workspace-mode-store'

const noop = () => {}
const basenameOf = (path: string) => path.split('/').filter(Boolean).at(-1) ?? path

function FileTabsBar({
  profile, files, toolbarRef,
}: {
  profile: string
  files: FilesWorkspaceState
  toolbarRef: (el: HTMLDivElement | null) => void
}) {
  const folderLabels = useMemo(
    () => disambiguatedFolders(files.tabs.map(f => f.path)),
    [files.tabs],
  )
  return (
    <div
      data-files-tabbar
      className="flex h-9 shrink-0 items-center justify-between gap-1 border-b border-border/60 bg-sidebar pe-2"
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
      <div ref={toolbarRef} className="flex shrink-0 items-center gap-0.5" />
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

  return (
    <section
      aria-label={t('Files')}
      data-files-workspace
      className="flex min-h-0 min-w-0 flex-1 overflow-hidden bg-background animate-enter motion-reduce:animate-none narrow:flex-col"
    >
      <div className="hidden h-8 shrink-0 items-center justify-between border-b border-border/60 bg-sidebar px-2 narrow:flex">
        <Button
          size="xs"
          variant="ghost"
          aria-expanded={narrowTreeOpen}
          onClick={() => setNarrowTreeOpen(v => !v)}
        >
          {narrowTreeOpen ? <ChevronDownIcon aria-hidden /> : <ChevronRightIcon aria-hidden />}
          <FolderTreeIcon aria-hidden />
          <span>{t('Files')}</span>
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
            onStart={onStart}
            onOpenFile={(path, mode) => workspaces.openFile(profile, path, mode)}
            onFileMoved={(from, to) => workspaces.moveFile(profile, from, to)}
            reveal={reveal}
            onRevealed={() => clearReveal(profile)}
            focusFilter={focusFilter}
            onFilterFocused={() => clearFocusFiles(profile)}
          />
        </Suspense>
      </aside>
      <div data-files-editor-column className="flex min-h-0 min-w-0 flex-1 flex-col bg-background">
        {files.tabs.length > 0 ? (
          <FileTabsBar profile={profile} files={files} toolbarRef={setToolbar} />
        ) : null}
        {activeTab ? (
          <Suspense fallback={<Skeleton className="m-4 min-h-0 flex-1" />}>
            <FilePane
              key={activeTab.path}
              profileId={profile}
              path={activeTab.path}
              running={running}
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
