/* One project in the profile's «Projects» card (docs/DESIGN.md §13): a folder
   with its sync as a dot, the name, one summary; the whole row folds out the
   details. One action beside it — «Terminal» in the project's folder while the
   machine runs; the rest is in the row's «⋯» menu. */
import { useState } from 'react'
import {
  CopyIcon, EllipsisIcon, FileIcon, FolderIcon, FolderOpenIcon, PlugIcon, SquareTerminalIcon, TrashIcon,
} from 'lucide-react'

import { CoreError, type ProjectFiles, type ProjectView } from '~/shared/api'
import { num, t, tn } from '~/shared/i18n'
import { desktopPlatform } from '~/shared/lib/platform'
import { Button, IconButton, InlineButton } from '~/shared/ui/button'
import { clipboard } from '~/shared/ui/context-menu'
import { showError } from '~/shared/ui/error-toast'
import { FailureNote } from '~/shared/ui/failure-note'
import { FoldRow } from '~/shared/ui/fold-row'
import { Menu, MenuItem, MenuPopup, MenuSeparator, MenuTrigger } from '~/shared/ui/menu'
import { NearView } from '~/shared/ui/near-view'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

import { conflictsWord, projectSummary, projectTone, projectToneHint } from './project-words'
import { Hint } from '~/shared/ui/hint'

export type ProjectActions = {
  /** Opens the «Connect external app» dialog pre-selected to this project's folder. */
  onConnect?: (p: ProjectView) => void
  /** Finder: the folder, or a file the sync reported in it. */
  onReveal: (p: ProjectView, file?: string) => void
  /** The profile's terminal, in the project's folder. */
  onTerminal: (p: ProjectView) => void
  onRemove: (p: ProjectView) => void
  /** Every file the sync reported: a view lists only the first few. */
  onFiles: (p: ProjectView) => Promise<ProjectFiles>
  /** How the machine changed a file waiting for review, with «Accept». */
  onReview: (p: ProjectView, file: string) => void
}

/** Rows of a long file list mounted together while near the viewport. */
const CHUNK = 50
/** A file row's height (`h-7`), for the space a chunk keeps while away. */
const ROW_PX = 28

function revealLabel(): string {
  const platform = desktopPlatform()
  if (platform === 'windows') return t('Show in File Explorer')
  return platform === 'linux' ? t('Show in file manager') : t('Show in Finder')
}

export function ProjectRow({ project: p, running, actions, firstCopy = false }: {
  project: ProjectView
  /** The machine runs: its terminal can open. */
  running: boolean
  actions: ProjectActions
  /** Saved from the machine and its first copy may still run (`first-copies.ts`). */
  firstCopy?: boolean
}) {
  const [open, setOpen] = useState(false)
  return (
    <FoldRow open={open} onOpenChange={setOpen} tone={projectTone(p, firstCopy)} toneHint={projectToneHint(projectTone(p, firstCopy))}
      icon={<FolderIcon aria-hidden />}
      title={<VisibleText text={p.name} />} label={p.name} summary={projectSummary(p, firstCopy)}
      actions={
        <>
          <IconButton
            label={t('Copy path {path}', { path: p.guestPath })}
            hint={t('Where this folder is inside the machine')}
            className="transition-opacity duration-hover any-hover:opacity-0 any-hover:group-hover/row:opacity-100 any-hover:group-focus-within/row:opacity-100"
            onClick={() => {
              void clipboard.write(p.guestPath).then(
                () => showToast(t('Copied {path}', { path: p.guestPath })),
                (e: unknown) => showError(e),
              )
            }}>
            <CopyIcon aria-hidden />
          </IconButton>
          {actions.onConnect ? (
            <Hint text={t('Open this folder in an editor or AI app')}>
              <Button size="xs" variant="ghost-muted" className="ms-0.5" onClick={() => actions.onConnect?.(p)}>
                <PlugIcon aria-hidden />
                {t('Open in…')}
              </Button>
            </Hint>
          ) : null}
          {running ? (
            <Button
              size="xs"
              variant="ghost-muted"
              className="ms-0.5 transition-opacity duration-hover any-hover:opacity-0 any-hover:group-hover/row:opacity-100 any-hover:group-focus-within/row:opacity-100"
              onClick={() => actions.onTerminal(p)}
            >
              <SquareTerminalIcon aria-hidden />
              {t('Terminal')}
            </Button>
          ) : null}
          <Menu>
            <MenuTrigger render={<IconButton label={t('More for {name}', { name: p.name })} />}>
              <EllipsisIcon aria-hidden />
            </MenuTrigger>
            <MenuPopup align="end">
              <MenuItem onClick={() => actions.onReveal(p)} hint={t('Show its copy on this computer')}>
                <FolderOpenIcon aria-hidden />
                {revealLabel()}
              </MenuItem>
              <MenuSeparator />
              <MenuItem variant="destructive" onClick={() => actions.onRemove(p)} hint={t('Stop syncing; both copies stay as they are')}>
                <TrashIcon aria-hidden />
                {t('Remove…')}
              </MenuItem>
            </MenuPopup>
          </Menu>
        </>
      }>
      <ProjectDetails project={p} actions={actions} />
    </FoldRow>
  )
}

/** The fold: both folders, what is skipped, and what needs a look. */
function ProjectDetails({ project: p, actions }: { project: ProjectView; actions: ProjectActions }) {
  // Every reported file, once asked for, while the counts stay what they were.
  const [all, setAll] = useState<{ counts: string; files: ProjectFiles } | null>(null)
  const [loading, setLoading] = useState(false)
  const counts = `${p.conflictCount}/${p.heldBackCount}/${p.guestKeptCount}/${p.toReviewCount}`
  const files = all?.counts === counts ? all.files : null
  const showAll = () => {
    if (loading) return
    setLoading(true)
    actions.onFiles(p).then(f => setAll({ counts, files: f }), () => { /* the list stays as it was */ })
      .finally(() => setLoading(false))
  }
  const more = { loading, onShowAll: showAll }
  return (
    <div className="ms-6 me-3 mb-3 flex flex-col gap-3 border-s border-border/60 ps-4 pt-1 text-xs" data-project-details={p.name}>
      <dl className="grid grid-cols-[max-content_minmax(0,1fr)] items-baseline gap-x-4 gap-y-1">
        <dt className="text-muted-foreground">{t('On this computer')}</dt>
        <dd className="min-w-0 truncate font-mono text-foreground"><VisibleText text={p.hostPath} /></dd>
        <dt className="text-muted-foreground">{t('In the machine')}</dt>
        <dd className="min-w-0 truncate font-mono text-foreground"><VisibleText text={p.guestPath} /></dd>
        <dt className="text-muted-foreground">{t('Ignored')}</dt>
        <dd className={p.ignore.length > 0 ? 'min-w-0 truncate font-mono text-foreground' : 'min-w-0 truncate text-muted-foreground'}>
          {p.ignore.length > 0 ? <VisibleText text={p.ignore.join(', ')} /> : t('Build outputs and system files only')}
        </dd>
      </dl>
      {p.state === 'off' ? <span className="text-muted-foreground">{t('Syncs while the machine runs.')}</span> : null}
      {p.state === 'error' && p.error ? <FailureNote error={new CoreError(p.error)} /> : null}
      {p.toReviewCount > 0 ? (
        <Files title={tn(p.toReviewCount, { one: '{n} file to review', other: '{n} files to review' })}
          note={tn(p.toReviewCount, {
            one: 'The machine changed a file that tools on this computer run by themselves. It waits until you accept it.',
            other: 'The machine changed files that tools on this computer run by themselves. Each waits until you accept it.',
          })}
          files={files?.toReview ?? p.toReview} count={p.toReviewCount} more={more}
          action={{ label: t('Review'), onClick: file => actions.onReview(p, file) }} />
      ) : null}
      {p.conflictCount > 0 ? (
        <Files title={conflictsWord(p.conflictCount)}
          note={t('Both sides were edited: the newer version stays, the other is kept beside it.')}
          files={files?.conflicts ?? p.conflicts} count={p.conflictCount} more={more}
          action={{ label: revealLabel(), onClick: file => actions.onReveal(p, file) }} />
      ) : null}
      {p.heldBackCount > 0 ? (
        <Files title={tn(p.heldBackCount, { one: '{n} file held back', other: '{n} files held back' })}
          note={tn(p.heldBackCount, {
            one: "It names this computer's home folder, so it stays on this computer.",
            other: "They name this computer's home folder, so they stay on this computer.",
          })}
          files={files?.heldBack ?? p.heldBack} count={p.heldBackCount} more={more}
          action={{ label: revealLabel(), onClick: file => actions.onReveal(p, file) }} />
      ) : null}
      {p.guestKeptCount > 0 ? (
        <Files title={tn(p.guestKeptCount, { one: '{n} file kept in the machine', other: '{n} files kept in the machine' })}
          note={tn(p.guestKeptCount, {
            one: 'The machine has its own version of a file only this computer gives (git settings, hooks): it is not taken.',
            other: 'The machine has its own versions of files only this computer gives (git settings, hooks): they are not taken.',
          })}
          files={files?.guestKept ?? p.guestKept} count={p.guestKeptCount} more={more} />
      ) : null}
      {p.putBack > 0 ? (
        <span className="text-muted-foreground">
          {tn(p.putBack, {
            one: 'The machine changed {n} file that comes from this computer only (editor settings): it was put back.',
            other: 'The machine changed {n} files that come from this computer only (editor settings): they were put back.',
          })}
        </span>
      ) : null}
      {p.notSynced > 0 ? (
        <span className="text-muted-foreground">
          {tn(p.notSynced, {
            one: '{n} path is not synced: unreadable, or a link out of the project.',
            other: '{n} paths are not synced: unreadable, or links out of the project.',
          })}
        </span>
      ) : null}
    </div>
  )
}

/** A sub-list of files the sync reported, each with its action when one
 *  applies («Show in Finder» only for a file this computer has, «Review»). A
 *  long list shows its first few and «Show all»; then the chunks after the
 *  first mount only near the viewport. */
function Files({ title, note, files, count, more, action }: {
  title: string
  note: string
  files: string[]
  /** How many there are; `files` may hold only the first few. */
  count: number
  more: { loading: boolean; onShowAll: () => void }
  action?: { label: string; onClick: (file: string) => void }
}) {
  const chunks: string[][] = []
  for (let i = 0; i < files.length; i += CHUNK) chunks.push(files.slice(i, i + CHUNK))
  return (
    <div className="flex flex-col gap-1.5 rounded-xl stage-panel px-3 py-2">
      <div className="flex flex-col gap-0.5">
        <span className="font-medium text-foreground">{title}</span>
        <span className="text-2xs text-muted-foreground">{note}</span>
      </div>
      <div className="stage-panel-divided">
        {chunks.map((chunk, i) => {
          const rows = chunk.map(file => (
            <div key={file} className="flex h-7 min-w-0 items-center gap-2">
              <FileIcon aria-hidden className="size-3.5 shrink-0 text-muted-foreground" />
              <span className="min-w-0 flex-1 truncate font-mono text-foreground"><VisibleText text={file} /></span>
              {action ? <InlineButton tone="muted" onClick={() => action.onClick(file)}>{action.label}</InlineButton> : null}
            </div>
          ))
          // The first chunk is where the fold opens: shown at once.
          return i === 0 ? <div key={i} className="stage-panel-divided">{rows}</div> : <NearView key={i} estimate={chunk.length * ROW_PX}>{rows}</NearView>
        })}
      </div>
      {count > files.length ? (
        <div className="flex h-6 items-center gap-2">
          <InlineButton tone="muted" disabled={more.loading} onClick={more.onShowAll}>
            {t('Show all {n}', { n: num(count, 0) })}
          </InlineButton>
          {more.loading ? <Spinner size="sm" tone="muted" /> : null}
        </div>
      ) : null}
    </div>
  )
}
