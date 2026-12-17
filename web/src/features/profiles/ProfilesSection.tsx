/* «Profiles» in the sidebar: a header with the count, Group/Sort menu, and
   FolderPlus (new folder), followed by a clean folder tree (with drag-and-drop
   and hover overflow menus), Status, Location, or flat list. Right-clicking
   any profile or folder offers the same actions. */
import { useCallback, useMemo, useRef, useState, type Dispatch, type MouseEvent, type RefObject, type SetStateAction } from 'react'
import { FolderPlusIcon } from 'lucide-react'

import { api, type ProfileFolder, type ProfileSummary } from '~/shared/api'
import { isPageAnswered, requestProgramPage, showInProfileBrowser } from '~/shared/browser-pages'
import { refreshFolders, useFolders } from '~/shared/folders-store'
import { t } from '~/shared/i18n'
import { groupProfiles, usePinnedProfiles, useProfileOrgPrefs, type ProfileGroup } from '~/shared/profile-org'
import { refreshProfiles } from '~/shared/profiles-store'
import { STORAGE_KEYS, readStored, writeStoredJson } from '~/shared/storage'
import { InlineButton } from '~/shared/ui/button'
import { CloneProfileDialog, cloneMenuLabel, isProfileCloneable } from '~/shared/ui/clone-profile-dialog'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { useContextItems } from '~/shared/ui/context-menu'
import { showError } from '~/shared/ui/error-toast'
import { ProfileAppearancePopover } from '~/shared/ui/profile-appearance-popover'
import { SidebarHeaderIconButton, SidebarListHeader } from '~/shared/ui/sidebar'
import { RowsSkeleton } from '~/shared/ui/skeleton'
import { VisibleText } from '~/shared/ui/visible-text'

import { BulkProfileBar } from './BulkProfileBar'
import { FolderDialog } from './FolderDialog'
import { ProfileOrgMenu } from './ProfileOrgMenu'
import { DeleteProfileDialog } from './ProfileRowMenu'
import { RenameProfileDialog } from './RenameProfileDialog'
import { SidebarProfileGroups } from './SidebarProfileGroups'
import type { SidebarRowActions } from './SidebarProfileRow'
import { isProfileDeletable, moveProfileToFolder, moveToFolderContextItems } from './folder-menu'
import { useProfileSelection } from './use-profile-selection'
import { useProfiles } from './useProfiles'

/** Rows the skeleton shows: about what a person keeps, so the list does not jump. */
const SKELETON_ROWS = 3
/** Numbered shortcuts (`mod+1`..`mod+9`) wired in `useAppKeys` via `profileAt`. */
const MAX_PROFILE_SHORTCUTS = 9

function readCollapsedFolders(): Set<string> {
  const raw = readStored(STORAGE_KEYS.sidebarCollapsedFolders)
  if (!raw) return new Set()
  try {
    const parsed: unknown = JSON.parse(raw)
    if (Array.isArray(parsed)) return new Set(parsed.filter((x): x is string => typeof x === 'string'))
  } catch {
    // Ignore malformed stored state.
  }
  return new Set()
}

function useCollapsedGroups(): [Set<string>, (id: string) => void, (id: string) => void] {
  const [collapsed, setCollapsed] = useState<Set<string>>(readCollapsedFolders)
  const toggle = useCallback((id: string) => {
    setCollapsed(prev => {
      const next = new Set(prev)
      if (next.has(id)) next.delete(id)
      else next.add(id)
      writeStoredJson(STORAGE_KEYS.sidebarCollapsedFolders, [...next])
      return next
    })
  }, [])
  const expand = useCallback((id: string) => {
    setCollapsed(prev => {
      if (!prev.has(id)) return prev
      const next = new Set(prev)
      next.delete(id)
      writeStoredJson(STORAGE_KEYS.sidebarCollapsedFolders, [...next])
      return next
    })
  }, [])
  return [collapsed, toggle, expand]
}

type FolderDialogState = { open: boolean; editing: ProfileFolder | null; initialIds: string[] }

function useProfilesContextMenu(
  listRef: RefObject<HTMLDivElement | null>,
  profiles: readonly ProfileSummary[],
  actions: SidebarRowActions,
) {
  useContextItems(listRef, e => {
    const target = e.target as Element | null
    const folderId = target?.closest<HTMLElement>('[data-folder-id]')?.dataset.folderId
    if (folderId) {
      const folder = actions.folders.find(f => f.id === folderId)
      return folder ? [
        { label: t('Rename'), run: () => actions.onEditFolder(folder) },
        { label: t('Delete…'), danger: true, run: () => actions.onDeleteFolder(folder), hint: t('Removes the folder only; its profiles stay, under All') },
      ] : null
    }
    const rowEl = target?.closest<HTMLElement>('[data-profile-id]')
    const profile = rowEl?.dataset.profileId ? profiles.find(p => p.id === rowEl.dataset.profileId) : undefined
    if (!profile) return null
    const stopped = isProfileDeletable(profile)
    const cloneable = isProfileCloneable(profile)
    return [
      ...(actions.onSelectMultiple ? [{
        label: t('Select'), run: () => actions.onSelectMultiple?.(profile.id), hint: t('Pick several profiles to act on them together'),
      }] : []),
      { label: actions.pinned.has(profile.id) ? t('Unpin') : t('Pin'), run: () => actions.onTogglePin(profile.id) },
      { label: t('Rename…'), run: () => actions.onRenameProfile(profile) },
      ...(actions.onCloneProfile ? [{
        label: cloneMenuLabel(profile),
        disabled: !cloneable,
        run: () => actions.onCloneProfile?.(profile),
        hint: t('A copy with a new identity; saved passwords and keys are not copied'),
      }] : []),
      ...moveToFolderContextItems(
        profile,
        actions.folders,
        () => actions.onCreateFolder(profile.id),
        () => actions.onEditAppearance(profile, rowEl ?? null),
      ),
      'sep',
      {
        label: stopped ? t('Delete…') : t('Delete (stop it first)'),
        danger: true,
        disabled: !stopped,
        run: () => actions.onDeleteProfile(profile),
        hint: t('Removes its machine and disk for good; project folders on this computer stay'),
      },
    ]
  })
}

function visibleGroupProfileIds(groups: readonly ProfileGroup[], collapsed: ReadonlySet<string>): string[] {
  const ids: string[] = []
  for (const g of groups) {
    const key = g.folder ? g.folder.id : g.key
    if (g.kind !== 'all' && g.kind !== 'ungrouped' && collapsed.has(key)) continue
    for (const p of g.items) ids.push(p.id)
  }
  return ids
}

function buildProfileSlots(profiles: readonly ProfileSummary[]): Map<string, number> {
  const slots = new Map<string, number>()
  for (let i = 0; i < Math.min(profiles.length, MAX_PROFILE_SHORTCUTS); i++) slots.set(profiles[i].id, i + 1)
  return slots
}

function openBrowserPromptIfWaiting(profile: ProfileSummary): void {
  if (!profile.browserWaiting) return
  if (profile.browserCap === 'ready') showInProfileBrowser(profile.id)
  else if (profile.browserPage && !isPageAnswered(profile.id, profile.browserOpened ?? 0)) {
    requestProgramPage(profile.id, profile.browserPage)
  }
}

export function ProfilesSection({
  selectedId,
  onSelect,
  onDeleted,
}: {
  selectedId: string | null
  onSelect: (id: string) => void
  onNew?: () => void
  onDeleted?: (id: string) => void
}) {
  const { state, reload } = useProfiles()
  const { folders } = useFolders()
  const { groupBy, sortBy, setGroupBy, setSortBy } = useProfileOrgPrefs()
  const { pinned, togglePin } = usePinnedProfiles()
  const [collapsed, toggleGroup, expandGroup] = useCollapsedGroups()
  const [folderDialog, setFolderDialog] = useState<FolderDialogState>({ open: false, editing: null, initialIds: [] })
  const [deletingFolder, setDeletingFolder] = useState<ProfileFolder | null>(null)
  const [appearance, setAppearance] = useState<{ id: string; anchor: HTMLElement | null } | null>(null)
  const [renamingProfile, setRenamingProfile] = useState<ProfileSummary | null>(null)
  const [cloningProfile, setCloningProfile] = useState<ProfileSummary | null>(null)
  const [deletingProfile, setDeletingProfile] = useState<ProfileSummary | null>(null)
  const listRef = useRef<HTMLDivElement>(null)

  const profiles = useMemo(() => (state.status === 'ready' ? state.profiles : []), [state])
  const groups = useMemo(
    () => groupProfiles(profiles, folders, groupBy, sortBy, undefined, pinned),
    [profiles, folders, groupBy, sortBy, pinned],
  )
  const visibleOrder = useMemo(() => visibleGroupProfileIds(groups, collapsed), [groups, collapsed])
  const selection = useProfileSelection(visibleOrder)
  const selectedProfiles = useMemo(
    () => profiles.filter(p => selection.selected.has(p.id)),
    [profiles, selection.selected],
  )
  const profileSlots = useMemo(() => buildProfileSlots(profiles), [profiles])

  const openCreateFolder = useCallback((moveProfileId?: string | string[]) => {
    const initialIds = Array.isArray(moveProfileId) ? moveProfileId : moveProfileId ? [moveProfileId] : []
    setFolderDialog({ open: true, editing: null, initialIds })
  }, [])
  const openEditFolder = useCallback((folder: ProfileFolder) => {
    setFolderDialog({ open: true, editing: folder, initialIds: [] })
  }, [])

  const rowActions: SidebarRowActions = {
    pinned,
    folders,
    onSelectMultiple: selection.toggle,
    onTogglePin: togglePin,
    onRenameProfile: setRenamingProfile,
    onCloneProfile: setCloningProfile,
    onEditAppearance: (profile, anchor) => setAppearance({ id: profile.id, anchor }),
    onCreateFolder: openCreateFolder,
    onDeleteProfile: setDeletingProfile,
    onEditFolder: openEditFolder,
    onDeleteFolder: setDeletingFolder,
  }
  useProfilesContextMenu(listRef, profiles, rowActions)

  const handleSelectProfile = useCallback((profile: ProfileSummary, event: MouseEvent<HTMLButtonElement>) => {
    if (selection.handleRowClick(profile.id, event)) return
    onSelect(profile.id)
    openBrowserPromptIfWaiting(profile)
  }, [onSelect, selection])

  const handleDropToFolder = useCallback((profileId: string, folderId: string | null) => {
    const profile = profiles.find(p => p.id === profileId)
    if (!profile || (profile.folder ?? null) === folderId) return
    if (folderId) expandGroup(folderId)
    moveProfileToFolder(profileId, folderId)
  }, [profiles, expandGroup])

  return (
    <section aria-label={t('Profiles')} className="mt-4 flex min-h-0 flex-1 flex-col">
      <SidebarListHeader
        title={t('Profiles')}
        count={state.status === 'ready' ? profiles.length : undefined}
        actions={(
          <SidebarHeaderActions
            groupBy={groupBy} sortBy={sortBy} onGroupBy={setGroupBy} onSortBy={setSortBy}
            onCreateFolder={() => openCreateFolder()}
          />
        )}
      />
      <BulkProfileBar
        variant="sidebar" selectedProfiles={selectedProfiles} totalCount={visibleOrder.length}
        folders={folders} pinned={pinned} onSelectAll={selection.selectAll} onClear={selection.clear}
        onCreateFolder={ids => { openCreateFolder(ids); selection.clear() }} onDeleted={onDeleted}
      />
      <div ref={listRef} className="flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto">
        {state.status === 'loading' ? <RowsSkeleton rows={SKELETON_ROWS} label={t('Loading profiles')} /> : null}
        {state.status === 'error' ? <ProfilesError message={state.message} onRetry={reload} /> : null}
        {state.status === 'ready' && profiles.length === 0 ? (
          <div className="flex h-7 items-center px-2.5 text-sm text-sidebar-muted-foreground">{t('No profiles yet')}</div>
        ) : null}
        {state.status === 'ready' && profiles.length > 0 ? (
          <SidebarProfileGroups
            groups={groups} groupBy={groupBy} folders={folders} collapsed={collapsed}
            profileSlots={profileSlots} selectedId={selectedId} bulkSelectedIds={selection.selected}
            actions={rowActions} onToggleGroup={toggleGroup} onSelect={handleSelectProfile}
            onDropToFolder={handleDropToFolder}
          />
        ) : null}
      </div>
      <ProfilesSectionDialogs
        profiles={profiles} groupBy={groupBy} setGroupBy={setGroupBy}
        folderDialog={folderDialog} setFolderDialog={setFolderDialog}
        deletingFolder={deletingFolder} setDeletingFolder={setDeletingFolder}
        appearance={appearance} setAppearance={setAppearance}
        renamingProfile={renamingProfile} setRenamingProfile={setRenamingProfile}
        cloningProfile={cloningProfile} setCloningProfile={setCloningProfile}
        deletingProfile={deletingProfile} setDeletingProfile={setDeletingProfile}
        onCloned={created => onSelect(created.id)}
        onDeleted={onDeleted}
      />
    </section>
  )
}

function ProfilesSectionDialogs({
  profiles, groupBy, setGroupBy, folderDialog, setFolderDialog, deletingFolder, setDeletingFolder,
  appearance, setAppearance, renamingProfile, setRenamingProfile, cloningProfile, setCloningProfile,
  deletingProfile, setDeletingProfile, onCloned, onDeleted,
}: {
  profiles: readonly ProfileSummary[]
  groupBy: ReturnType<typeof useProfileOrgPrefs>['groupBy']
  setGroupBy: ReturnType<typeof useProfileOrgPrefs>['setGroupBy']
  folderDialog: FolderDialogState
  setFolderDialog: Dispatch<SetStateAction<FolderDialogState>>
  deletingFolder: ProfileFolder | null
  setDeletingFolder: (folder: ProfileFolder | null) => void
  appearance: { id: string; anchor: HTMLElement | null } | null
  setAppearance: (next: { id: string; anchor: HTMLElement | null } | null) => void
  renamingProfile: ProfileSummary | null
  setRenamingProfile: (profile: ProfileSummary | null) => void
  cloningProfile: ProfileSummary | null
  setCloningProfile: (profile: ProfileSummary | null) => void
  deletingProfile: ProfileSummary | null
  setDeletingProfile: (profile: ProfileSummary | null) => void
  onCloned?: (created: ProfileSummary) => void
  onDeleted?: (id: string) => void
}) {
  const appearanceProfile = appearance ? profiles.find(p => p.id === appearance.id) : undefined
  return (
    <>
      <FolderDialog
        open={folderDialog.open} folder={folderDialog.editing} profiles={profiles} initialProfileIds={folderDialog.initialIds}
        onOpenChange={open => setFolderDialog(prev => (open ? { ...prev, open } : { open: false, editing: null, initialIds: [] }))}
        onSaved={() => { if (!folderDialog.editing && groupBy !== 'folders') setGroupBy('folders') }}
      />
      <RenameProfileDialog
        open={renamingProfile !== null}
        profile={renamingProfile}
        onOpenChange={open => { if (!open) setRenamingProfile(null) }}
      />
      <CloneProfileDialog
        open={cloningProfile !== null}
        profile={cloningProfile}
        onOpenChange={open => { if (!open) setCloningProfile(null) }}
        onCloned={onCloned}
      />
      {appearanceProfile ? (
        <ProfileAppearancePopover
          profile={appearanceProfile} open={appearance !== null} anchor={appearance?.anchor}
          side="right" align="start" onOpenChange={open => { if (!open) setAppearance(null) }}
        />
      ) : null}
      <DeleteProfileDialog
        profile={deletingProfile}
        onClose={() => setDeletingProfile(null)}
        onDeleted={onDeleted}
      />
      <ConfirmDialog open={deletingFolder !== null}
        title={deletingFolder ? <VisibleText text={t('Delete «{name}»?', { name: deletingFolder.name })} /> : ''}
        action={t('Delete folder')} destructive
        onClose={() => setDeletingFolder(null)}
        onConfirm={() => {
          if (!deletingFolder) return
          api.deleteFolder(deletingFolder.id).then(() => { refreshFolders(); refreshProfiles() }, showError)
        }}>
        {t('The folder is removed. Its profiles stay in All.')}
      </ConfirmDialog>
    </>
  )
}

function SidebarHeaderActions({ groupBy, sortBy, onGroupBy, onSortBy, onCreateFolder }: {
  groupBy: ReturnType<typeof useProfileOrgPrefs>['groupBy']
  sortBy: ReturnType<typeof useProfileOrgPrefs>['sortBy']
  onGroupBy: ReturnType<typeof useProfileOrgPrefs>['setGroupBy']
  onSortBy: ReturnType<typeof useProfileOrgPrefs>['setSortBy']
  onCreateFolder: () => void
}) {
  return (
    <span className="flex items-center">
      <ProfileOrgMenu groupBy={groupBy} sortBy={sortBy} onGroupBy={onGroupBy} onSortBy={onSortBy} />
      <SidebarHeaderIconButton label={t('New folder')} data-keep-menu="" onClick={onCreateFolder}>
        <FolderPlusIcon />
      </SidebarHeaderIconButton>
    </span>
  )
}

function ProfilesError({ message, onRetry }: { message: string; onRetry: () => void }) {
  return (
    <div className="flex flex-col items-start gap-1 px-2.5 py-1 text-xs">
      <span className="text-sidebar-foreground">{t("Couldn't load profiles")}</span>
      <span className="line-clamp-2 text-2xs text-sidebar-muted-foreground"><VisibleText text={message} /></span>
      <InlineButton tone="muted" onClick={onRetry}>{t('Retry')}</InlineButton>
    </div>
  )
}
