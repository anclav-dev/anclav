/* Folder controls for the Overview's Machines card:
   - `FolderTabsBar`: Telegram-style horizontal folder tab strip (`All N |
     <Folder> K | +`) with right-click and «⋯» Rename / Delete actions.
   - `RowFolderMenu`: trailing «⋯» menu on a machine row with the «Move to
     folder» submenu. */
import { useRef } from 'react'
import {
  CheckSquareIcon, CopyPlusIcon, EllipsisIcon, FolderIcon, FolderInputIcon, FolderOpenIcon,
  PaletteIcon, PencilIcon, PinIcon, PinOffIcon, TagIcon, Trash2Icon, XIcon,
} from 'lucide-react'

import type { ProfileFolder, ProfileSummary } from '~/shared/api'
import { folderIconColorClass } from '~/shared/folders-store'
import { num, t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { Button, IconButton } from '~/shared/ui/button'
import { cloneMenuLabel, isProfileCloneable } from '~/shared/ui/clone-profile-dialog'
import { useContextItems } from '~/shared/ui/context-menu'
import { FolderSwatch } from '~/shared/ui/folder-tag'
import {
  Menu, MenuItem, MenuPopup, MenuRadioGroup, MenuRadioItem, MenuSeparator,
  MenuSub, MenuSubPopup, MenuSubTrigger, MenuTrigger,
} from '~/shared/ui/menu'
import { Tabs, TabsCount, TabsList, TabsTab } from '~/shared/ui/tabs'
import { VisibleText } from '~/shared/ui/visible-text'

import { isProfileDeletable, moveProfileToFolder } from './folder-menu'
import { Hint } from '~/shared/ui/hint'

export const ALL_FOLDER_TAB = 'all'
const NO_FOLDER_VALUE = '__none__'

/** Telegram-style horizontal folder tab strip in the Machines card header. */
export function FolderTabsBar({ profiles, folders, activeTab, onSelect, onEdit, onDelete }: {
  profiles: ProfileSummary[] | null
  folders: ProfileFolder[]
  activeTab: string
  onSelect: (tab: string) => void
  onEdit: (folder: ProfileFolder) => void
  onDelete: (folder: ProfileFolder) => void
}) {
  const tabsRef = useRef<HTMLDivElement>(null)
  const activeFolder = activeTab === ALL_FOLDER_TAB ? undefined : folders.find(f => f.id === activeTab)

  useContextItems(tabsRef, e => {
    const id = (e.target as Element | null)?.closest<HTMLElement>('[data-folder-id]')?.dataset.folderId
    const folder = id ? folders.find(f => f.id === id) : undefined
    if (!folder) return null
    return [
      { label: t('Rename'), run: () => onEdit(folder) },
      { label: t('Delete…'), danger: true, run: () => onDelete(folder), hint: t('Removes the folder only; its profiles stay, under All') },
    ]
  })

  const countIn = (folderId: string) => profiles?.filter(p => p.folder === folderId).length ?? 0

  return (
    <div ref={tabsRef} className="-mb-px flex h-10 min-w-0 flex-1 items-center gap-1">
      <Tabs value={activeTab} onValueChange={onSelect} look="header" className="min-w-0">
        <TabsList aria-label={t('Folders')}>
          <TabsTab value={ALL_FOLDER_TAB}>
            <span>{t('All')}</span>
            {profiles !== null ? <TabsCount>{num(profiles.length, 0)}</TabsCount> : null}
          </TabsTab>
          {folders.map(folder => {
            const Icon = activeTab === folder.id ? FolderOpenIcon : FolderIcon
            return (
              <TabsTab key={folder.id} value={folder.id} data-folder-id={folder.id}>
                <Icon aria-hidden className={cn('size-3.5 shrink-0', folderIconColorClass(folder.color))} />
                <span className="max-w-32 truncate"><VisibleText text={folder.name} /></span>
                {profiles !== null ? <TabsCount>{num(countIn(folder.id), 0)}</TabsCount> : null}
              </TabsTab>
            )
          })}
        </TabsList>
      </Tabs>
      {activeFolder ? (
        <Menu>
          <MenuTrigger render={
            <IconButton label={t('Folder actions')} hint={t('Rename or delete this folder')}>
              <EllipsisIcon aria-hidden />
            </IconButton>
          } />
          <MenuPopup align="start">
            <MenuItem onClick={() => onEdit(activeFolder)}>{t('Rename')}</MenuItem>
            <MenuItem variant="destructive" onClick={() => onDelete(activeFolder)}
              hint={t('Removes the folder only; its profiles stay, under All')}>{t('Delete…')}</MenuItem>
          </MenuPopup>
        </Menu>
      ) : null}
    </div>
  )
}

/** Trailing «⋯» menu on a machine row with Pin, Rename, Clone, Move to folder, Icon & color, Delete. */
export function RowFolderMenu({
  profile, folders, pinned = false, onSelectMultiple, onTogglePin, onRename, onClone, onCreateFolder, onEditAppearance, onDelete,
}: {
  profile: ProfileSummary
  folders: ProfileFolder[]
  pinned?: boolean
  onSelectMultiple?: () => void
  onTogglePin?: () => void
  onRename?: () => void
  onClone?: () => void
  onCreateFolder: () => void
  onEditAppearance?: (anchor: HTMLElement | null) => void
  onDelete?: () => void
}) {
  const current = profile.folder ?? NO_FOLDER_VALUE
  const cloneable = isProfileCloneable(profile)
  const stopped = isProfileDeletable(profile)
  const triggerRef = useRef<HTMLButtonElement>(null)
  return (
    <Menu>
      <MenuTrigger render={
        <IconButton ref={triggerRef} label={t('Profile actions')} hint={t('Pin, rename, clone, move or delete this profile')}>
          <EllipsisIcon aria-hidden />
        </IconButton>
      } />
      <MenuPopup align="end">
        {onSelectMultiple ? (
          <MenuItem onClick={onSelectMultiple} hint={t('Pick several profiles to act on them together')}>
            <CheckSquareIcon aria-hidden />
            <span>{t('Select')}</span>
          </MenuItem>
        ) : null}
        {onTogglePin ? (
          <MenuItem onClick={onTogglePin} hint={pinned ? t('Sort it with the others again') : t('Keep it at the top of the list')}>
            {pinned ? <PinOffIcon aria-hidden /> : <PinIcon aria-hidden />}
            <span>{pinned ? t('Unpin') : t('Pin')}</span>
          </MenuItem>
        ) : null}
        {onRename ? (
          <MenuItem onClick={onRename}>
            <PencilIcon aria-hidden />
            <span>{t('Rename…')}</span>
          </MenuItem>
        ) : null}
        {onClone ? (
          <MenuItem disabled={!cloneable} onClick={onClone}
            hint={t('A copy with a new identity; saved passwords and keys are not copied')}>
            <CopyPlusIcon aria-hidden />
            <span>{cloneMenuLabel(profile)}</span>
          </MenuItem>
        ) : null}
        <MenuSub>
          <MenuSubTrigger>
            <FolderInputIcon aria-hidden />
            <span>{t('Move to folder')}</span>
          </MenuSubTrigger>
          <MenuSubPopup>
            <MenuRadioGroup
              value={current}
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
              {folders.length > 0 ? <MenuSeparator /> : null}
              <MenuRadioItem value={NO_FOLDER_VALUE}>{t('No folder')}</MenuRadioItem>
            </MenuRadioGroup>
            <MenuSeparator />
            <MenuItem onClick={onCreateFolder}>{t('New folder…')}</MenuItem>
          </MenuSubPopup>
        </MenuSub>
        {onEditAppearance ? (
          <MenuItem onClick={() => onEditAppearance(triggerRef.current)}>
            <PaletteIcon aria-hidden />
            <span>{t('Icon & color…')}</span>
          </MenuItem>
        ) : null}
        {onDelete ? (
          <>
            <MenuSeparator />
            <MenuItem variant="destructive" disabled={!stopped} onClick={onDelete}
              hint={t('Removes its machine and disk for good; project folders on this computer stay')}>
              <Trash2Icon aria-hidden />
              <span>{stopped ? t('Delete…') : t('Delete (stop it first)')}</span>
            </MenuItem>
          </>
        ) : null}
      </MenuPopup>
    </Menu>
  )
}

/** Compact tag filter strip shown under the Machines header only when at least one profile has tags. */
export function TagFilterBar({ tags, activeTag, onSelect }: {
  tags: readonly string[]
  activeTag: string | null
  onSelect: (tag: string | null) => void
}) {
  if (tags.length === 0) return null
  return (
    <div role="region" aria-label={t('Filter by tag')} className="flex flex-wrap items-center gap-1 stage-panel-border-b px-4 py-1.5">
      <TagIcon aria-hidden className="me-0.5 size-3 shrink-0 text-muted-foreground" />
      {tags.map(tag => {
        const selected = activeTag === tag
        return (
          <Hint key={tag} text={selected ? t('Show all profiles again') : t('Show only profiles with this tag')}>
          <Button
            size="xs"
            variant={selected ? 'secondary' : 'ghost'}
            aria-pressed={selected}
            onClick={() => onSelect(selected ? null : tag)}
          >
            <VisibleText text={tag} />
          </Button>
          </Hint>
        )
      })}
      {activeTag ? (
        <IconButton label={t('Clear tag filter')} hint={t('Show all profiles again')} onClick={() => onSelect(null)}>
          <XIcon aria-hidden />
        </IconButton>
      ) : null}
    </div>
  )
}
