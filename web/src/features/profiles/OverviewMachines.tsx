/* The Overview's machines, one unified card (docs/DESIGN.md §14): when grouped
   by Folders, shows Telegram-style folder tabs (`All N | <Folder> K`); when
   grouped by Status or Location, shows clean section sub-headers; when None,
   shows a flat list. Right side has `Import…` + `+ New profile` (Group/Sort
   and New folder live once in the sidebar header). */
import { useMemo, useRef, useState, type ReactNode } from 'react'
import { LaptopIcon, PlusIcon, ServerIcon, UploadIcon } from 'lucide-react'

import { api, type Overview, type ProfileFolder, type ProfileSummary } from '~/shared/api'
import { refreshFolders } from '~/shared/folders-store'
import { num, t } from '~/shared/i18n'
import { togglePinnedProfile, type ProfileGroup, type ProfileGroupBy, type ProfileSortBy } from '~/shared/profile-org'
import { refreshProfiles } from '~/shared/profiles-store'
import { AnimatedHeight } from '~/shared/ui/animated-height'
import { Button } from '~/shared/ui/button'
import { CloneProfileDialog, cloneMenuLabel, isProfileCloneable } from '~/shared/ui/clone-profile-dialog'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { useContextItems } from '~/shared/ui/context-menu'
import { Dot } from '~/shared/ui/dot'
import { showError } from '~/shared/ui/error-toast'
import { Panel } from '~/shared/ui/panel'
import { MachineRowsSkeleton } from '~/shared/ui/page-skeletons'
import { ProfileAppearancePopover } from '~/shared/ui/profile-appearance-popover'
import { VisibleText } from '~/shared/ui/visible-text'

import { BulkProfileBar } from './BulkProfileBar'
import { FolderDialog } from './FolderDialog'
import { DeleteProfileDialog } from './ProfileRowMenu'
import { RenameProfileDialog } from './RenameProfileDialog'
import { isProfileDeletable, moveToFolderContextItems } from './folder-menu'
import { ALL_FOLDER_TAB, FolderTabsBar, TagFilterBar } from './OverviewFolders'
import { useFilteredMachines } from './use-filtered-machines'
import { MachineRow } from './OverviewMachineRow'
import type { MachineSort, Open, OverviewStats } from './overview-stats'
import { useProfileSelection } from './use-profile-selection'
import type { ExitAddresses } from './useExitAddress'

const SKELETON_ROWS = 3

function MachinesDialogs({
  ordered, folderDialog, setFolderDialog, deleting, setDeleting, appearance, setAppearance,
  renaming, setRenaming, deletingProfile, setDeletingProfile,
  cloning, setCloning, onCloned, selectedTab, setSelectedTab,
}: {
  ordered: ProfileSummary[] | null
  folderDialog: { open: boolean; editing: ProfileFolder | null; initialIds: string[] }
  setFolderDialog: (next: { open: boolean; editing: ProfileFolder | null; initialIds: string[] }) => void
  deleting: ProfileFolder | null
  setDeleting: (folder: ProfileFolder | null) => void
  appearance: { id: string; anchor: HTMLElement | null } | null
  setAppearance: (next: { id: string; anchor: HTMLElement | null } | null) => void
  renaming: ProfileSummary | null
  setRenaming: (profile: ProfileSummary | null) => void
  deletingProfile: ProfileSummary | null
  setDeletingProfile: (profile: ProfileSummary | null) => void
  cloning: ProfileSummary | null
  setCloning: (profile: ProfileSummary | null) => void
  onCloned: (created: ProfileSummary) => void
  selectedTab: string
  setSelectedTab: (tab: string) => void
}) {
  const appearanceProfile = appearance && ordered ? ordered.find(p => p.id === appearance.id) : undefined
  return (
    <>
      <FolderDialog
        open={folderDialog.open} folder={folderDialog.editing} profiles={ordered ?? undefined} initialProfileIds={folderDialog.initialIds}
        onOpenChange={open => setFolderDialog(open ? { ...folderDialog, open } : { open: false, editing: null, initialIds: [] })}
        onSaved={saved => { if (!folderDialog.editing) setSelectedTab(saved.id) }}
      />
      <RenameProfileDialog open={renaming !== null} profile={renaming} onOpenChange={open => { if (!open) setRenaming(null) }} />
      <DeleteProfileDialog profile={deletingProfile} onClose={() => setDeletingProfile(null)} />
      <CloneProfileDialog
        open={cloning !== null}
        profile={cloning}
        onOpenChange={open => { if (!open) setCloning(null) }}
        onCloned={onCloned}
      />
      {appearanceProfile ? (
        <ProfileAppearancePopover
          profile={appearanceProfile} open={appearance !== null} anchor={appearance?.anchor}
          side="bottom" align="end" onOpenChange={open => { if (!open) setAppearance(null) }}
        />
      ) : null}
      <ConfirmDialog open={deleting !== null}
        title={deleting ? <VisibleText text={t('Delete «{name}»?', { name: deleting.name })} /> : ''}
        action={t('Delete folder')} destructive
        onClose={() => setDeleting(null)}
        onConfirm={() => {
          if (!deleting) return
          const id = deleting.id
          api.deleteFolder(id).then(() => {
            if (selectedTab === id) setSelectedTab(ALL_FOLDER_TAB)
            refreshFolders()
            refreshProfiles()
          }, showError)
        }}>
        {t('The folder is removed. Its profiles stay in All.')}
      </ConfirmDialog>
    </>
  )
}

export function MachinesSection({
  profiles, folders, overview, addresses, now,
  groupBy = 'folders', sort, onOpen, onNew, onImport,
}: {
  profiles: ProfileSummary[] | null
  folders: ProfileFolder[]
  overview: Overview | null
  stats?: OverviewStats | null
  addresses: ExitAddresses
  now: number
  groupBy?: ProfileGroupBy
  onGroupBy?: (next: ProfileGroupBy) => void
  sort: ProfileSortBy | MachineSort
  onSort?: (next: ProfileSortBy) => void
  onOpen: Open
  onNew: () => void
  onImport?: () => void
}) {
  const [selectedTab, setSelectedTab] = useState<string>(ALL_FOLDER_TAB)
  const [selectedTag, setSelectedTag] = useState<string | null>(null)
  const [folderDialog, setFolderDialog] = useState<{ open: boolean; editing: ProfileFolder | null; initialIds: string[] }>({
    open: false, editing: null, initialIds: [],
  })
  const [deleting, setDeleting] = useState<ProfileFolder | null>(null)
  const [appearance, setAppearance] = useState<{ id: string; anchor: HTMLElement | null } | null>(null)
  const [renaming, setRenaming] = useState<ProfileSummary | null>(null)
  const [deletingProfile, setDeletingProfile] = useState<ProfileSummary | null>(null)
  const [cloning, setCloning] = useState<ProfileSummary | null>(null)
  const listRef = useRef<HTMLDivElement>(null)

  const {
    pinned, folderById, activeTab, allTags, activeTag, ordered, grouped, shown, visibleOrder,
  } = useFilteredMachines({ profiles, folders, overview, groupBy, sort, selectedTab, selectedTag })
  const selection = useProfileSelection(visibleOrder)
  const selectedProfiles = useMemo(
    () => (ordered ?? []).filter(p => selection.selected.has(p.id)),
    [ordered, selection.selected],
  )
  const openCreateFolder = (moveProfileId?: string | string[]) => {
    const initialIds = Array.isArray(moveProfileId) ? moveProfileId : moveProfileId ? [moveProfileId] : []
    setFolderDialog({ open: true, editing: null, initialIds })
  }
  const openEditFolder = (folder: ProfileFolder) => setFolderDialog({ open: true, editing: folder, initialIds: [] })

  useContextItems(listRef, e => {
    if (!ordered) return null
    const rowEl = (e.target as Element | null)?.closest<HTMLElement>('[data-profile-id]')
    const profile = rowEl?.dataset.profileId ? ordered.find(p => p.id === rowEl.dataset.profileId) : undefined
    if (!profile) return null
    const stopped = isProfileDeletable(profile)
    return [
      { label: t('Select'), run: () => selection.toggle(profile.id), hint: t('Pick several profiles to act on them together') },
      { label: pinned.has(profile.id) ? t('Unpin') : t('Pin'), run: () => togglePinnedProfile(profile.id) },
      { label: t('Rename…'), run: () => setRenaming(profile) },
      {
        label: cloneMenuLabel(profile), disabled: !isProfileCloneable(profile), run: () => setCloning(profile),
        hint: t('A copy with a new identity; saved passwords and keys are not copied'),
      },
      ...moveToFolderContextItems(profile, folders, () => openCreateFolder(profile.id), () => setAppearance({ id: profile.id, anchor: rowEl ?? null })),
      'sep',
      {
        label: stopped ? t('Delete…') : t('Delete (stop it first)'), danger: true, disabled: !stopped, run: () => setDeletingProfile(profile),
        hint: t('Removes its machine and disk for good; project folders on this computer stay'),
      },
    ]
  })

  const renderRow = (p: ProfileSummary) => (
    <div key={p.id} data-profile-id={p.id} data-bulk-selected={selection.selected.has(p.id) ? '' : undefined}>
      <MachineRow
        profile={p} pinned={pinned.has(p.id)}
        folder={((groupBy === 'folders' && activeTab === ALL_FOLDER_TAB) || groupBy !== 'folders') && p.folder ? folderById.get(p.folder) : undefined}
        folders={folders} glance={overview?.profiles.find(g => g.id === p.id)} loaded={overview !== null}
        address={addresses[p.id]} now={now} bulkMode={selection.active} bulkSelected={selection.selected.has(p.id)}
        onRowClick={e => selection.handleRowClick(p.id, e)} onSelectMultiple={() => selection.toggle(p.id)}
        onTogglePin={() => togglePinnedProfile(p.id)} onRename={() => setRenaming(p)} onDelete={() => setDeletingProfile(p)}
        onOpen={onOpen} onClone={() => setCloning(p)} onCreateFolder={() => openCreateFolder(p.id)} onEditAppearance={anchor => setAppearance({ id: p.id, anchor })}
      />
    </div>
  )

  return (
    <>
      <Panel flush>
        <MachinesHeader
          groupBy={groupBy}
          ordered={ordered} folders={folders} activeTab={activeTab} hasProfiles={profiles !== null && profiles.length > 0}
          onSelectTab={setSelectedTab}
          onEditFolder={openEditFolder} onDeleteFolder={setDeleting} onNew={onNew} onImport={onImport}
        />
        <TagFilterBar tags={allTags} activeTag={activeTag} onSelect={setSelectedTag} />
        <AnimatedHeight>
          <BulkProfileBar variant="toolbar" selectedProfiles={selectedProfiles} totalCount={visibleOrder.length}
            folders={folders} pinned={pinned} onSelectAll={selection.selectAll} onClear={selection.clear}
            onCreateFolder={ids => { openCreateFolder(ids); selection.clear() }} />
        </AnimatedHeight>
        <div ref={listRef}>
          <MachineListBody ordered={ordered} totalProfiles={profiles?.length ?? 0} activeTag={activeTag}
            onClearTag={() => setSelectedTag(null)} grouped={grouped} shown={shown} renderRow={renderRow}
            onNew={onNew} onImport={onImport} />
        </div>
      </Panel>
      <MachinesDialogs
        ordered={profiles} folderDialog={folderDialog} setFolderDialog={setFolderDialog}
        deleting={deleting} setDeleting={setDeleting} appearance={appearance} setAppearance={setAppearance}
        renaming={renaming} setRenaming={setRenaming} deletingProfile={deletingProfile} setDeletingProfile={setDeletingProfile}
        cloning={cloning} setCloning={setCloning} onCloned={created => onOpen(created.id, 'overview')}
        selectedTab={selectedTab} setSelectedTab={setSelectedTab}
      />
    </>
  )
}

function MachinesHeader({
  groupBy, ordered, folders, activeTab, hasProfiles,
  onSelectTab, onEditFolder, onDeleteFolder, onNew, onImport,
}: {
  groupBy: ProfileGroupBy
  ordered: ProfileSummary[] | null
  folders: ProfileFolder[]
  activeTab: string
  hasProfiles: boolean
  onSelectTab: (tab: string) => void
  onEditFolder: (folder: ProfileFolder) => void
  onDeleteFolder: (folder: ProfileFolder) => void
  onNew: () => void
  onImport?: () => void
}) {
  return (
    <div className="flex h-10 items-center justify-between gap-3 stage-panel-border-b px-4">
      {groupBy === 'folders' ? (
        <FolderTabsBar
          profiles={ordered} folders={folders} activeTab={activeTab}
          onSelect={onSelectTab} onEdit={onEditFolder} onDelete={onDeleteFolder}
        />
      ) : (
        <div className="flex min-w-0 items-center gap-2 text-sm font-medium text-foreground">
          <span>{t('Machines')}</span>
          {ordered !== null ? <span className="text-xs tabular-nums text-muted-foreground">{num(ordered.length, 0)}</span> : null}
        </div>
      )}
      <MachinesActions hasProfiles={hasProfiles} loading={ordered === null} onNew={onNew} onImport={onImport} />
    </div>
  )
}

function MachineListBody({ ordered, totalProfiles, activeTag, onClearTag, grouped, shown, renderRow, onNew, onImport }: {
  ordered: ProfileSummary[] | null
  totalProfiles: number
  activeTag: string | null
  onClearTag: () => void
  grouped: ProfileGroup[] | null
  shown: ProfileSummary[] | null
  renderRow: (p: ProfileSummary) => ReactNode
  onNew: () => void
  onImport?: () => void
}) {
  if (!ordered) return <MachineRowsSkeleton rows={SKELETON_ROWS} label={t('Loading profiles')} />
  let content: ReactNode
  if (totalProfiles === 0) {
    content = (
      <div className="flex min-h-11 items-center justify-between gap-3 px-4 py-3 text-sm text-muted-foreground">
        <span>{t('No profiles yet')}</span>
        <div className="flex items-center gap-1.5">
          {onImport ? (
            <Button size="xs" variant="outline" onClick={onImport}>
              <UploadIcon aria-hidden />
              {t('Import…')}
            </Button>
          ) : null}
          <Button size="xs" variant="default" onClick={onNew}>
            <PlusIcon aria-hidden />
            {t('New profile')}
          </Button>
        </div>
      </div>
    )
  } else if (grouped) {
    content = grouped.length === 0 && activeTag ? (
      <div className="flex min-h-11 items-center justify-between gap-3 px-4 py-3 text-sm text-muted-foreground">
        <span>{t('No profiles match this tag')}</span>
        <Button size="xs" variant="outline" onClick={onClearTag}>{t('Clear filter')}</Button>
      </div>
    ) : (
      grouped.map(group => <MachineGroupBlock key={group.key} group={group} renderRow={renderRow} />)
    )
  } else if (!shown || shown.length === 0) {
    content = (
      <div className="flex min-h-11 items-center justify-between gap-3 px-4 py-3 text-sm text-muted-foreground">
        <span>{activeTag ? t('No profiles match this tag') : t('No profiles in this folder')}</span>
        {activeTag ? <Button size="xs" variant="outline" onClick={onClearTag}>{t('Clear filter')}</Button> : null}
      </div>
    )
  } else {
    content = shown.map(renderRow)
  }
  return <div className="stage-panel-divided animate-fade-in motion-reduce:animate-none">{content}</div>
}

function MachineGroupBlock({ group, renderRow }: { group: ProfileGroup; renderRow: (p: ProfileSummary) => ReactNode }) {
  return (
    <div className="stage-panel-divided">
      <div className="flex h-8 items-center gap-2 bg-secondary px-4 text-xs font-medium text-muted-foreground">
        {group.kind === 'status' ? <Dot tone={group.statusKind === 'running' ? 'ok' : 'off'} /> : null}
        {group.kind === 'location' ? (
          group.locationKind === 'server'
            ? <ServerIcon aria-hidden className="size-3.5 shrink-0" />
            : <LaptopIcon aria-hidden className="size-3.5 shrink-0" />
        ) : null}
        <span className="truncate"><VisibleText text={group.label} /></span>
        <span className="tabular-nums text-2xs">{num(group.items.length, 0)}</span>
      </div>
      {group.items.map(renderRow)}
    </div>
  )
}

function MachinesActions({ hasProfiles, loading, onNew, onImport }: {
  hasProfiles: boolean
  loading: boolean
  onNew: () => void
  onImport?: () => void
}) {
  return (
    <div className="flex shrink-0 items-center gap-1.5">
      {loading || hasProfiles ? (
        <>
          {onImport ? (
            <Button size="xs" variant="outline" onClick={onImport}>
              <UploadIcon aria-hidden />
              {t('Import…')}
            </Button>
          ) : null}
          <Button size="xs" variant="default" onClick={onNew}>
            <PlusIcon aria-hidden />
            {t('New profile')}
          </Button>
        </>
      ) : null}
    </div>
  )
}
