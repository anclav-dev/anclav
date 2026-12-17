/* Shared profile action menu and delete confirmation dialog used by `ProfilesSection`. */
import type { ReactElement } from 'react'
import {
  CheckSquareIcon,
  CopyPlusIcon,
  FolderInputIcon,
  FolderPlusIcon,
  PaletteIcon,
  PencilIcon,
  PinIcon,
  PinOffIcon,
  Trash2Icon,
} from 'lucide-react'

import { api, type ProfileFolder, type ProfileSummary } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { unpinProfile } from '~/shared/profile-org'
import { refreshProfiles } from '~/shared/profiles-store'
import { cloneMenuLabel, isProfileCloneable } from '~/shared/ui/clone-profile-dialog'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { showError } from '~/shared/ui/error-toast'
import { FolderSwatch } from '~/shared/ui/folder-tag'
import {
  Menu,
  MenuItem,
  MenuPopup,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuSub,
  MenuSubPopup,
  MenuSubTrigger,
  MenuTrigger,
} from '~/shared/ui/menu'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

import { isProfileDeletable, moveProfileToFolder } from './folder-menu'
import { withHint } from '~/shared/ui/hint'

const NO_FOLDER_VALUE = '__none__'

/** Shared profile overflow menu: Pin/Unpin, Rename, Icon & color, Move to folder, Delete. */
export function ProfileActionMenu({
  profile,
  folders,
  pinned,
  trigger,
  align = 'end',
  side = 'bottom',
  onOpenChange,
  onSelectMultiple,
  onTogglePin,
  onRename,
  onClone,
  onEditAppearance,
  onCreateFolder,
  onDelete,
}: {
  profile: ProfileSummary
  folders: readonly ProfileFolder[]
  pinned: boolean
  trigger: ReactElement
  align?: 'start' | 'center' | 'end'
  side?: 'top' | 'bottom' | 'left' | 'right'
  onOpenChange?: (open: boolean) => void
  onSelectMultiple?: () => void
  onTogglePin: () => void
  onRename: () => void
  onClone?: () => void
  onEditAppearance: () => void
  onCreateFolder: () => void
  onDelete: () => void
}) {
  const stopped = isProfileDeletable(profile)
  const cloneable = isProfileCloneable(profile)
  const currentFolder = profile.folder ?? NO_FOLDER_VALUE

  return (
    <Menu onOpenChange={onOpenChange}>
      {withHint(<MenuTrigger render={trigger} />, t('Pin, rename, clone, move or delete this profile'))}
      <MenuPopup align={align} side={side}>
        {onSelectMultiple ? (
          <MenuItem onClick={onSelectMultiple} hint={t('Pick several profiles to act on them together')}>
            <CheckSquareIcon aria-hidden />
            <span>{t('Select')}</span>
          </MenuItem>
        ) : null}
        <MenuItem onClick={onTogglePin} hint={pinned ? t('Sort it with the others again') : t('Keep it at the top of the list')}>
          {pinned ? <PinOffIcon aria-hidden /> : <PinIcon aria-hidden />}
          <span>{pinned ? t('Unpin') : t('Pin')}</span>
        </MenuItem>
        <MenuItem onClick={onRename}>
          <PencilIcon aria-hidden />
          <span>{t('Rename…')}</span>
        </MenuItem>
        {onClone ? (
          <MenuItem disabled={!cloneable} onClick={onClone}
            hint={t('A copy with a new identity; saved passwords and keys are not copied')}>
            <CopyPlusIcon aria-hidden />
            <span>{cloneMenuLabel(profile)}</span>
          </MenuItem>
        ) : null}
        <MenuItem onClick={onEditAppearance}>
          <PaletteIcon aria-hidden />
          <span>{t('Icon & color…')}</span>
        </MenuItem>
        {folders.length > 0 ? (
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
                  moveProfileToFolder(profile.id, v === NO_FOLDER_VALUE ? null : v)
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
        ) : (
          <MenuItem onClick={onCreateFolder}>
            <FolderPlusIcon aria-hidden />
            <span>{t('New folder…')}</span>
          </MenuItem>
        )}
        <MenuSeparator />
        <MenuItem variant="destructive" disabled={!stopped} onClick={onDelete}
          hint={t('Removes its machine and disk for good; project folders on this computer stay')}>
          <Trash2Icon aria-hidden />
          <span>{stopped ? t('Delete…') : t('Delete (stop it first)')}</span>
        </MenuItem>
      </MenuPopup>
    </Menu>
  )
}

/** Shared destructive confirmation dialog for deleting a profile. */
export function DeleteProfileDialog({ profile, onClose, onDeleted }: {
  profile: ProfileSummary | null
  onClose: () => void
  onDeleted?: (id: string) => void
}) {
  const remove = () => {
    if (!profile) return
    const { id, name } = profile
    api.deleteProfile(id).then(() => {
      unpinProfile(id)
      showToast(t('{name} deleted', { name }))
      refreshProfiles()
      onDeleted?.(id)
    }, showError)
  }

  return (
    <ConfirmDialog
      open={profile !== null}
      title={profile ? <VisibleText text={t('Delete «{name}»?', { name: profile.name })} /> : ''}
      action={t('Delete profile')}
      destructive
      onClose={onClose}
      onConfirm={remove}
    >
      {!profile || profile.projects === 0
        ? t('Its machine, disk and ssh keys are removed for good.')
        : tn(profile.projects, {
          one: 'Its machine, disk and ssh keys are removed for good. Its project’s folder on this computer stays.',
          other: 'Its machine, disk and ssh keys are removed for good. Its projects’ folders on this computer stay.',
        })}
    </ConfirmDialog>
  )
}
