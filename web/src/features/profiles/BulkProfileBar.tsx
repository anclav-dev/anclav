/* Compact bulk action bar for multi-selected profiles in both the Sidebar
   (`variant="sidebar"`) and the Home Overview (`variant="toolbar"`).
   Supports moving to a folder, starting/stopping machines, pinning/unpinning,
   and deleting stopped profiles with confirmation. */
import { useState, type ReactNode } from 'react'
import {
  FolderInputIcon,
  FolderPlusIcon,
  PinIcon,
  PinOffIcon,
  PlayIcon,
  SquareIcon,
  Trash2Icon,
  XIcon,
} from 'lucide-react'

import { api, type ProfileFolder, type ProfileSummary } from '~/shared/api'
import { startMachineWithCheck } from '~/shared/start-resources'
import { t, tn } from '~/shared/i18n'
import { setProfilesPinned, unpinProfile } from '~/shared/profile-org'
import { refreshProfiles } from '~/shared/profiles-store'
import { Button, IconButton, InlineButton } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { showError } from '~/shared/ui/error-toast'
import { FolderSwatch } from '~/shared/ui/folder-tag'
import { Menu, MenuItem, MenuPopup, MenuSeparator, MenuTrigger } from '~/shared/ui/menu'
import { Spinner } from '~/shared/ui/spinner'
import { StartButton } from '~/shared/ui/start-button'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

import { isProfileDeletable } from './folder-menu'
import { Hint } from '~/shared/ui/hint'

type BusyKind = 'move' | 'start' | 'stop' | 'delete' | null

function reportSettled(results: PromiseSettledResult<unknown>[]): number {
  let ok = 0
  let firstErr: unknown
  for (const r of results) {
    if (r.status === 'fulfilled') ok += 1
    else if (firstErr === undefined) firstErr = r.reason
  }
  if (firstErr !== undefined) showError(firstErr)
  return ok
}

async function moveProfilesBatch(ids: readonly string[], folderId: string | null): Promise<boolean> {
  const ok = reportSettled(await Promise.allSettled(ids.map(id => api.setProfileFolder(id, folderId))))
  if (ok > 0) refreshProfiles()
  return ok > 0
}

async function powerProfilesBatch(targets: readonly ProfileSummary[], kind: 'start' | 'stop'): Promise<void> {
  if (kind === 'start') {
    let ok = 0
    for (const p of targets) {
      try {
        if (await startMachineWithCheck(p.id)) ok += 1
      } catch (e: unknown) {
        showError(e)
      }
    }
    if (ok > 0) {
      refreshProfiles()
      showToast(tn(ok, { one: 'Started {n} profile', other: 'Started {n} profiles' }))
    }
    return
  }
  const ok = reportSettled(await Promise.allSettled(targets.map(p => api.stopMachine(p.id))))
  if (ok > 0) {
    refreshProfiles()
    showToast(tn(ok, { one: 'Stopped {n} profile', other: 'Stopped {n} profiles' }))
  }
}

async function deleteProfilesBatch(
  deletable: readonly ProfileSummary[],
  onDeleted?: (id: string) => void,
): Promise<boolean> {
  const results = await Promise.allSettled(deletable.map(async p => {
    await api.deleteProfile(p.id)
    return p.id
  }))
  const deletedIds: string[] = []
  let firstErr: unknown
  for (const r of results) {
    if (r.status === 'fulfilled') deletedIds.push(r.value)
    else if (firstErr === undefined) firstErr = r.reason
  }
  if (firstErr !== undefined) showError(firstErr)
  for (const id of deletedIds) {
    unpinProfile(id)
    onDeleted?.(id)
  }
  if (deletedIds.length > 0) {
    refreshProfiles()
    showToast(tn(deletedIds.length, { one: 'Deleted {n} profile', other: 'Deleted {n} profiles' }))
    return true
  }
  return false
}

export function BulkProfileBar({
  variant,
  selectedProfiles,
  totalCount,
  folders,
  pinned,
  onSelectAll,
  onClear,
  onCreateFolder,
  onDeleted,
}: {
  variant: 'sidebar' | 'toolbar'
  selectedProfiles: readonly ProfileSummary[]
  totalCount: number
  folders: readonly ProfileFolder[]
  pinned: ReadonlySet<string>
  onSelectAll: () => void
  onClear: () => void
  onCreateFolder: (ids: string[]) => void
  onDeleted?: (id: string) => void
}) {
  const [busy, setBusy] = useState<BusyKind>(null)
  const [confirmDelete, setConfirmDelete] = useState(false)

  if (selectedProfiles.length === 0) return null

  const ids = selectedProfiles.map(p => p.id)
  const startable = selectedProfiles.filter(p => p.state === 'stopped' || p.state === 'failed')
  const stoppable = selectedProfiles.filter(p => p.state === 'running')
  const deletable = selectedProfiles.filter(isProfileDeletable)
  const runningBlocked = selectedProfiles.length - deletable.length
  const allPinned = selectedProfiles.every(p => pinned.has(p.id))

  const withBusy = (kind: Exclude<BusyKind, null>, work: () => Promise<void>) => {
    setBusy(kind)
    void work().finally(() => setBusy(null))
  }

  const barProps: BarViewProps = {
    count: selectedProfiles.length,
    allSelected: selectedProfiles.length >= totalCount,
    busy,
    canStart: startable.length > 0,
    canStop: stoppable.length > 0,
    canDelete: deletable.length > 0,
    allPinned,
    folderMenu: (
      <BulkFolderMenu
        compact={variant === 'sidebar'}
        disabled={busy !== null}
        busy={busy === 'move'}
        folders={folders}
        onMove={folderId => withBusy('move', async () => {
          if (await moveProfilesBatch(ids, folderId)) onClear()
        })}
        onCreateFolder={() => onCreateFolder(ids)}
      />
    ),
    onSelectAll,
    onClear,
    onStart: () => withBusy('start', () => powerProfilesBatch(startable, 'start')),
    onStop: () => withBusy('stop', () => powerProfilesBatch(stoppable, 'stop')),
    onTogglePin: () => setProfilesPinned(ids, !allPinned),
    onDelete: () => setConfirmDelete(true),
  }

  return (
    <>
      {variant === 'sidebar' ? <SidebarBulkBar {...barProps} /> : <ToolbarBulkBar {...barProps} />}
      <ConfirmDialog
        open={confirmDelete && deletable.length > 0}
        title={tn(deletable.length, { one: 'Delete {n} profile?', other: 'Delete {n} profiles?' })}
        action={t('Delete selected')}
        destructive
        onClose={() => setConfirmDelete(false)}
        onConfirm={() => withBusy('delete', async () => {
          if (await deleteProfilesBatch(deletable, onDeleted)) onClear()
        })}
      >
        <span>
          {t('Their machines, disks and ssh keys are removed for good. Project folders on this computer stay.')}
          {runningBlocked > 0 ? (
            <span className="mt-1.5 block text-warning-foreground">
              {tn(runningBlocked, {
                one: '{n} running profile will be skipped (stop it first).',
                other: '{n} running profiles will be skipped (stop them first).',
              })}
            </span>
          ) : null}
        </span>
      </ConfirmDialog>
    </>
  )
}

type BarViewProps = {
  count: number
  allSelected: boolean
  busy: BusyKind
  canStart: boolean
  canStop: boolean
  canDelete: boolean
  allPinned: boolean
  folderMenu: ReactNode
  onSelectAll: () => void
  onClear: () => void
  onStart: () => void
  onStop: () => void
  onTogglePin: () => void
  onDelete: () => void
}

function SidebarBulkBar(p: BarViewProps) {
  return (
    <div
      role="toolbar"
      aria-label={t('Bulk profile actions')}
      className="mb-1.5 flex flex-col gap-1.5 rounded-md border border-border/60 bg-secondary px-2 py-1.5"
    >
      <div className="flex items-center gap-2">
        <span className="truncate text-xs font-medium tabular-nums text-foreground">
          {tn(p.count, { one: '{n} selected', other: '{n} selected' })}
        </span>
        {!p.allSelected ? (
          <InlineButton tone="muted" onClick={p.onSelectAll}>{t('Select all')}</InlineButton>
        ) : null}
        <IconButton label={t('Clear selection')} className="ms-auto" onClick={p.onClear}>
          <XIcon aria-hidden />
        </IconButton>
      </div>
      <div className="flex items-center gap-0.5">
        {p.folderMenu}
        {p.canStart ? (
          <IconButton label={t('Start selected')} hint={t('Turns on the selected machines that are off')} disabled={p.busy !== null} onClick={p.onStart}>
            {p.busy === 'start' ? <Spinner size="xs" /> : <PlayIcon aria-hidden />}
          </IconButton>
        ) : null}
        {p.canStop ? (
          <IconButton label={t('Stop selected')} hint={t('Turns off the running ones among the selected, without asking')}
            disabled={p.busy !== null} onClick={p.onStop}>
            {p.busy === 'stop' ? <Spinner size="xs" /> : <SquareIcon aria-hidden />}
          </IconButton>
        ) : null}
        <IconButton label={p.allPinned ? t('Unpin') : t('Pin')} disabled={p.busy !== null} onClick={p.onTogglePin}>
          {p.allPinned ? <PinOffIcon aria-hidden /> : <PinIcon aria-hidden />}
        </IconButton>
        <IconButton
          label={p.canDelete ? t('Delete…') : t('Delete (stop running first)')}
          hint={t('Deletes the stopped ones for good; running ones are skipped')}
          variant="ghost-destructive"
          disabled={p.busy !== null || !p.canDelete}
          className="ms-auto"
          onClick={p.onDelete}
        >
          {p.busy === 'delete' ? <Spinner size="xs" /> : <Trash2Icon aria-hidden />}
        </IconButton>
      </div>
    </div>
  )
}

function ToolbarBulkBar(p: BarViewProps) {
  return (
    <div
      role="toolbar"
      aria-label={t('Bulk profile actions')}
      className="flex flex-wrap items-center gap-2 border-b border-border/60 bg-secondary px-4 py-2"
    >
      <span className="text-xs font-medium tabular-nums text-foreground">
        {tn(p.count, { one: '{n} selected', other: '{n} selected' })}
      </span>
      {!p.allSelected ? (
        <InlineButton tone="muted" onClick={p.onSelectAll}>{t('Select all')}</InlineButton>
      ) : null}
      <div className="ms-auto flex flex-wrap items-center gap-1.5">
        {p.folderMenu}
        {p.canStart ? (
          <Hint wrap text={t('Turns on the selected machines that are off')}>
            <StartButton size="xs" variant="outline" busy={p.busy === 'start'} disabled={p.busy !== null} onClick={p.onStart} />
          </Hint>
        ) : null}
        {p.canStop ? (
          <Hint wrap text={t('Turns off the running ones among the selected, without asking')}>
            <Button size="xs" variant="outline" disabled={p.busy !== null} onClick={p.onStop}>
              {p.busy === 'stop' ? <Spinner size="xs" /> : <SquareIcon aria-hidden />}
              {t('Stop')}
            </Button>
          </Hint>
        ) : null}
        <Button size="xs" variant="outline" disabled={p.busy !== null} onClick={p.onTogglePin}>
          {p.allPinned ? <PinOffIcon aria-hidden /> : <PinIcon aria-hidden />}
          {p.allPinned ? t('Unpin') : t('Pin')}
        </Button>
        <Hint wrap text={t('Deletes the stopped ones for good; running ones are skipped')}>
          <Button
            size="xs"
            variant="ghost-destructive"
            disabled={p.busy !== null || !p.canDelete}
            onClick={p.onDelete}
          >
            {p.busy === 'delete' ? <Spinner size="xs" /> : <Trash2Icon aria-hidden />}
            {p.canDelete ? t('Delete…') : t('Delete (stop running first)')}
          </Button>
        </Hint>
        <IconButton label={t('Clear selection')} onClick={p.onClear}>
          <XIcon aria-hidden />
        </IconButton>
      </div>
    </div>
  )
}

function BulkFolderMenu({ compact, disabled, busy, folders, onMove, onCreateFolder }: {
  compact: boolean
  disabled: boolean
  busy: boolean
  folders: readonly ProfileFolder[]
  onMove: (folderId: string | null) => void
  onCreateFolder: () => void
}) {
  return (
    <Menu>
      <MenuTrigger
        render={compact ? (
          <IconButton label={t('Move to folder')} disabled={disabled}>
            {busy ? <Spinner size="xs" /> : <FolderInputIcon aria-hidden />}
          </IconButton>
        ) : (
          <Button size="xs" variant="outline" disabled={disabled}>
            {busy ? <Spinner size="xs" /> : <FolderInputIcon aria-hidden />}
            {t('Move to folder')}
          </Button>
        )}
      />
      <MenuPopup align="start">
        {folders.map(f => (
          <MenuItem key={f.id} onClick={() => onMove(f.id)}>
            <span className="flex min-w-0 items-center gap-2">
              <FolderSwatch color={f.color} />
              <span className="truncate"><VisibleText text={f.name} /></span>
            </span>
          </MenuItem>
        ))}
        {folders.length > 0 ? <MenuSeparator /> : null}
        <MenuItem onClick={() => onMove(null)}>
          <span>{t('No folder')}</span>
        </MenuItem>
        <MenuSeparator />
        <MenuItem onClick={onCreateFolder}>
          <FolderPlusIcon aria-hidden />
          <span>{t('New folder…')}</span>
        </MenuItem>
      </MenuPopup>
    </Menu>
  )
}
