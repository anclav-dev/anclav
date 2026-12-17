/* Unified profile overflow menu (`⋯`) in `ProfileTopBar`: consolidates power
   actions (Restart, Stop — never orange), Copy ssh (and Terminal for Private
   Browser), Open in Terminal, Rename, Icon & color, Pin, Move to folder, Clone,
   Export, Manage modules…, and Delete into one cleanly grouped menu. */
import { useState } from 'react'
import {
  BlocksIcon, CircleStopIcon, CopyIcon, CopyPlusIcon, DownloadIcon, EllipsisIcon, FolderInputIcon,
  FolderPlusIcon, PaletteIcon, PencilIcon, PinIcon, PinOffIcon, SlidersHorizontalIcon,
  SquareArrowOutUpRightIcon, SquareTerminalIcon, Trash2Icon,
} from 'lucide-react'

import { ExportProfileDialog } from '~/features/bundle'
import { api, type ProfileFolder, type ProfileSummary } from '~/shared/api'
import { useFolders } from '~/shared/folders-store'
import { t, tn } from '~/shared/i18n'
import { unpinProfile, usePinnedProfiles } from '~/shared/profile-org'
import { refreshProfiles, useProfiles } from '~/shared/profiles-store'
import { IconButton } from '~/shared/ui/button'
import { CloneProfileDialog, cloneMenuLabel, isProfileCloneable } from '~/shared/ui/clone-profile-dialog'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { showError } from '~/shared/ui/error-toast'
import { FolderDialog } from '~/shared/ui/folder-dialog'
import { FolderSwatch } from '~/shared/ui/folder-tag'
import {
  Menu, MenuItem, MenuPopup, MenuRadioGroup, MenuRadioItem, MenuSeparator,
  MenuSub, MenuSubPopup, MenuSubTrigger, MenuTrigger,
} from '~/shared/ui/menu'
import { RestartIcon } from '~/shared/ui/restart-icon'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

import { copySshCommand, openInTerminal } from './connect'
import { CustomizeHubDialog } from './CustomizeHubDialog'

export type ProfileMenuTarget = ProfileSummary & { encrypted?: boolean }

const NO_FOLDER_VALUE = '__none__'

function FolderMenuSection({
  folders,
  currentFolder,
  onMoveFolder,
  onCreateFolder,
}: {
  folders: readonly ProfileFolder[]
  currentFolder: string
  onMoveFolder: (folderId: string | null) => void
  onCreateFolder: () => void
}) {
  if (folders.length === 0) {
    return (
      <MenuItem onClick={onCreateFolder}>
        <FolderPlusIcon aria-hidden />
        {t('New folder…')}
      </MenuItem>
    )
  }
  return (
    <MenuSub>
      <MenuSubTrigger>
        <FolderInputIcon aria-hidden />
        <span>{t('Move to folder')}</span>
      </MenuSubTrigger>
      <MenuSubPopup>
        <MenuRadioGroup
          value={currentFolder}
          onValueChange={v => {
            if (typeof v !== 'string') return
            onMoveFolder(v === NO_FOLDER_VALUE ? null : v)
          }}
        >
          {folders.map(f => (
            <MenuRadioItem key={f.id} value={f.id}>
              <span className="flex min-w-0 items-center gap-2">
                <FolderSwatch color={f.color} />
                <span className="truncate"><VisibleText text={f.name} /></span>
              </span>
            </MenuRadioItem>
          ))}
          <MenuSeparator />
          <MenuRadioItem value={NO_FOLDER_VALUE}>{t('No folder')}</MenuRadioItem>
        </MenuRadioGroup>
        <MenuSeparator />
        <MenuItem onClick={onCreateFolder}>{t('New folder…')}</MenuItem>
      </MenuSubPopup>
    </MenuSub>
  )
}

function ProfileMenuDialogs({
  profile: p, allProfiles, creatingFolder, setCreatingFolder, cloning, setCloning,
  exporting, setExporting, customizingHub, setCustomizingHub, deleting, setDeleting,
  onFolderChanged, onCloned, onRemove,
}: {
  profile: ProfileMenuTarget
  allProfiles: readonly ProfileSummary[] | undefined
  creatingFolder: boolean
  setCreatingFolder: (open: boolean) => void
  cloning: boolean
  setCloning: (open: boolean) => void
  exporting: boolean
  setExporting: (open: boolean) => void
  customizingHub: boolean
  setCustomizingHub: (open: boolean) => void
  deleting: boolean
  setDeleting: (open: boolean) => void
  onFolderChanged?: (folderId: string | null) => void
  onCloned?: (id: string) => void
  onRemove: () => void
}) {
  return (
    <>
      <FolderDialog
        open={creatingFolder}
        folder={null}
        profiles={allProfiles}
        initialProfileIds={[p.id]}
        onOpenChange={setCreatingFolder}
        onSaved={(saved, movedIds) => {
          if (movedIds.includes(p.id)) onFolderChanged?.(saved.id)
        }}
      />
      <CloneProfileDialog
        open={cloning}
        profile={p}
        onOpenChange={setCloning}
        onCloned={created => onCloned?.(created.id)}
      />
      <ExportProfileDialog open={exporting} profile={p} onOpenChange={setExporting} />
      <CustomizeHubDialog open={customizingHub} profile={p} onOpenChange={setCustomizingHub} />
      <ConfirmDialog open={deleting} title={<VisibleText text={t('Delete «{name}»?', { name: p.name })} />} action={t('Delete profile')}
        destructive onClose={() => setDeleting(false)} onConfirm={onRemove}>
        {p.projects === 0 ? t('Its machine, disk and ssh keys are removed for good.')
          : tn(p.projects, {
            one: 'Its machine, disk and ssh keys are removed for good. Its project’s folder on this computer stays.',
            other: 'Its machine, disk and ssh keys are removed for good. Its projects’ folders on this computer stay.',
          })}
      </ConfirmDialog>
    </>
  )
}

type ProfileMenuItemsProps = {
  profile: ProfileMenuTarget
  canConnect: boolean
  canTerminal: boolean
  canStop: boolean
  canRestart: boolean
  busy: boolean
  restarting: boolean
  browserOnly: boolean
  pinned: boolean
  folders: readonly ProfileFolder[]
  stopped: boolean
  cloneable: boolean
  onRestart?: () => void
  onStop?: () => void
  onTerminal?: () => void
  onRename?: () => void
  onEditAppearance?: () => void
  onModules?: () => void
  onCustomizeHub: () => void
  onTogglePin: () => void
  onMoveFolder: (folderId: string | null) => void
  onCreateFolder: () => void
  onClone: () => void
  onExport: () => void
  onDelete: () => void
}

function ProfileMenuItems({
  profile: p, canConnect, canTerminal, canStop, canRestart, busy, restarting, browserOnly, pinned, folders,
  stopped, cloneable, onRestart, onStop, onTerminal, onRename, onEditAppearance, onModules,
  onCustomizeHub, onTogglePin, onMoveFolder, onCreateFolder, onClone, onExport, onDelete,
}: ProfileMenuItemsProps) {
  return (
    <MenuPopup align="end">
      {canRestart && onRestart ? (
        <MenuItem disabled={busy} onClick={onRestart} hint={t('Turn the machine off and on again; open programs close')}>
          {restarting ? <Spinner size="xs" /> : <RestartIcon aria-hidden />}
          {restarting ? t('Restarting') : t('Restart')}
        </MenuItem>
      ) : null}
      {canStop && onStop ? (
        <MenuItem variant="destructive" disabled={busy} onClick={onStop} hint={t('Turn the machine off; its disk and files stay')}>
          <CircleStopIcon aria-hidden />
          {t('Stop')}
        </MenuItem>
      ) : null}
      <MenuItem disabled={!canConnect} onClick={() => { void copySshCommand(p.id) }}
        hint={canConnect ? t('A command that opens this machine from any terminal') : t('Start the machine first')}>
        <CopyIcon aria-hidden />
        {t('Copy the ssh command')}
      </MenuItem>
      {browserOnly && onTerminal ? (
        <MenuItem disabled={!canTerminal} onClick={onTerminal} hint={t('The command line built into anclav')}>
          <SquareTerminalIcon aria-hidden />
          {t('Terminal')}
        </MenuItem>
      ) : null}
      <MenuItem disabled={!canConnect} onClick={() => openInTerminal(p.id)}
        hint={canConnect ? t('Open this machine in your computer\'s own Terminal app') : t('Start the machine first')}>
        <SquareArrowOutUpRightIcon aria-hidden />
        {t('Open in Terminal')}
      </MenuItem>
      <MenuSeparator />
      {onRename ? (
        <MenuItem onClick={onRename}>
          <PencilIcon aria-hidden />
          {t('Rename')}
        </MenuItem>
      ) : null}
      {onEditAppearance ? (
        <MenuItem onClick={onEditAppearance}>
          <PaletteIcon aria-hidden />
          {t('Icon & color…')}
        </MenuItem>
      ) : null}
      <MenuItem onClick={onTogglePin}>
        {pinned ? <PinOffIcon aria-hidden /> : <PinIcon aria-hidden />}
        {pinned ? t('Unpin') : t('Pin')}
      </MenuItem>
      <FolderMenuSection
        folders={folders}
        currentFolder={p.folder ?? NO_FOLDER_VALUE}
        onMoveFolder={onMoveFolder}
        onCreateFolder={onCreateFolder}
      />
      <MenuItem disabled={!cloneable} onClick={onClone} hint={t('A copy with a new identity; saved passwords and keys are not copied')}>
        <CopyPlusIcon aria-hidden />
        {cloneMenuLabel(p)}
      </MenuItem>
      <MenuItem onClick={onExport} hint={t('Save the profile as one encrypted file, to back it up or move it')}>
        <DownloadIcon aria-hidden />
        {t('Export…')}
      </MenuItem>
      {onModules ? (
        <MenuItem onClick={onModules} hint={t('Turn optional parts on or off: agents, browser, vault, identity')}>
          <BlocksIcon aria-hidden />
          {t('Manage modules…')}
        </MenuItem>
      ) : null}
      <MenuItem onClick={onCustomizeHub} hint={t('Choose which blocks this page shows')}>
        <SlidersHorizontalIcon aria-hidden />
        {t('Customize hub…')}
      </MenuItem>
      <MenuSeparator />
      <MenuItem variant="destructive" disabled={!stopped} onClick={onDelete}
        hint={t('Removes its machine and disk for good; project folders on this computer stay')}>
        <Trash2Icon aria-hidden />
        {stopped ? t('Delete…') : t('Delete (stop it first)')}
      </MenuItem>
    </MenuPopup>
  )
}

export function ProfileMenu({
  profile: p, canConnect, canTerminal = true, canStop = false, canRestart = false, busy = false,
  restarting = false, browserOnly = false, onRestart, onStop, onTerminal, onRename,
  onEditAppearance, onModules, onCustomizeHub, onFolderChanged, onDeleted, onCloned,
}: {
  profile: ProfileMenuTarget
  canConnect: boolean
  canTerminal?: boolean
  canStop?: boolean
  canRestart?: boolean
  busy?: boolean
  restarting?: boolean
  browserOnly?: boolean
  onRestart?: () => void
  onStop?: () => void
  onTerminal?: () => void
  onRename?: () => void
  onEditAppearance?: () => void
  onModules?: () => void
  onCustomizeHub?: () => void
  onFolderChanged?: (folderId: string | null) => void
  onDeleted: () => void
  onCloned?: (id: string) => void
}) {
  const { folders } = useFolders()
  const { state: profilesState } = useProfiles()
  const { isPinned, togglePin } = usePinnedProfiles()
  const [deleting, setDeleting] = useState(false)
  const [exporting, setExporting] = useState(false)
  const [cloning, setCloning] = useState(false)
  const [creatingFolder, setCreatingFolder] = useState(false)
  const [customizingHub, setCustomizingHub] = useState(false)

  const allProfiles = profilesState.status === 'ready' ? profilesState.profiles : undefined
  const moveFolder = (folderId: string | null) => {
    api.setProfileFolder(p.id, folderId).then(() => {
      refreshProfiles()
      onFolderChanged?.(folderId)
    }, showError)
  }
  const remove = () => {
    api.deleteProfile(p.id).then(() => {
      unpinProfile(p.id)
      showToast(t('{name} deleted', { name: p.name }))
      refreshProfiles()
      onDeleted()
    }, (e: unknown) => showError(e))
  }

  const handleCustomizeHub = () => {
    onCustomizeHub?.()
    setCustomizingHub(true)
  }

  return (
    <>
      <Menu>
        <MenuTrigger render={<IconButton label={t('More for {name}', { name: p.name })}
          hint={t('Power, connect, organize, export or delete')} size="icon-xs" variant="ghost-muted" />}>
          <EllipsisIcon aria-hidden />
        </MenuTrigger>
        <ProfileMenuItems
          profile={p}
          canConnect={canConnect}
          canTerminal={canTerminal}
          canStop={canStop}
          canRestart={canRestart}
          busy={busy}
          restarting={restarting}
          browserOnly={browserOnly}
          pinned={isPinned(p.id)}
          folders={folders}
          stopped={p.state === 'stopped' || p.state === 'failed'}
          cloneable={isProfileCloneable(p)}
          onRestart={onRestart}
          onStop={onStop}
          onTerminal={onTerminal}
          onRename={onRename}
          onEditAppearance={onEditAppearance}
          onModules={onModules}
          onCustomizeHub={handleCustomizeHub}
          onTogglePin={() => togglePin(p.id)}
          onMoveFolder={moveFolder}
          onCreateFolder={() => setCreatingFolder(true)}
          onClone={() => setCloning(true)}
          onExport={() => setExporting(true)}
          onDelete={() => setDeleting(true)}
        />
      </Menu>
      <ProfileMenuDialogs
        profile={p}
        allProfiles={allProfiles}
        creatingFolder={creatingFolder}
        setCreatingFolder={setCreatingFolder}
        cloning={cloning}
        setCloning={setCloning}
        exporting={exporting}
        setExporting={setExporting}
        customizingHub={customizingHub}
        setCustomizingHub={setCustomizingHub}
        deleting={deleting}
        setDeleting={setDeleting}
        onFolderChanged={onFolderChanged}
        onCloned={onCloned}
        onRemove={remove}
      />
    </>
  )
}
