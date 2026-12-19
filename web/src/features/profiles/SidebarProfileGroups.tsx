/* Sidebar profile list groups: minimal folder tree with bare outline folder
   icons, indented child rows, flat ungrouped rows (no fake folder header),
   drag-and-drop onto folders / remove-from-folder drop zone, Status / Location
   grouping, or a flat list. Hovering any folder reveals a trailing overflow
   menu without layout shift. */
import { useState, type MouseEvent } from 'react'
import {
  FolderIcon,
  FolderOpenIcon,
  LaptopIcon,
  MoreHorizontalIcon,
  PencilIcon,
  ServerIcon,
  Trash2Icon,
} from 'lucide-react'

import type { ProfileFolder, ProfileSummary } from '~/shared/api'
import { folderIconColorClass } from '~/shared/folders-store'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import type { ProfileGroup, ProfileGroupBy } from '~/shared/profile-org'
import { Dot } from '~/shared/ui/dot'
import { Menu, MenuItem, MenuPopup, MenuTrigger } from '~/shared/ui/menu'
import { SidebarMenuButton } from '~/shared/ui/sidebar'
import { VisibleText } from '~/shared/ui/visible-text'

import { SidebarProfileRow, type SidebarRowActions } from './SidebarProfileRow'
import {
  PROFILE_DRAG_MIME, UNGROUPED_DROP, useSidebarDrag, type DragHandlers,
} from './use-sidebar-drag'

export { PROFILE_DRAG_MIME }

export function SidebarProfileGroups({
  groups,
  groupBy,
  folders,
  collapsed,
  profileSlots,
  selectedId,
  bulkSelectedIds,
  actions,
  onToggleGroup,
  onSelect,
  onDropToFolder,
}: {
  groups: readonly ProfileGroup[]
  groupBy: ProfileGroupBy
  folders: readonly ProfileFolder[]
  collapsed: ReadonlySet<string>
  profileSlots: ReadonlyMap<string, number>
  selectedId: string | null
  bulkSelectedIds?: ReadonlySet<string>
  actions: SidebarRowActions
  onToggleGroup: (key: string) => void
  onSelect: (profile: ProfileSummary, event: MouseEvent<HTMLButtonElement>) => void
  onDropToFolder: (profileId: string, folderId: string | null) => void
}) {
  const bulkMode = Boolean(bulkSelectedIds && bulkSelectedIds.size > 0)
  const canDrag = !bulkMode && groupBy === 'folders' && folders.length > 0
  const allProfiles = groups.flatMap(g => g.items)
  const drag = useSidebarDrag(canDrag, allProfiles, folders, onDropToFolder)

  if (groups.length === 1 && groups[0].kind === 'all') {
    return (
      <>
        {groups[0].items.map(profile => (
          <SidebarProfileRow key={profile.id} profile={profile} slot={profileSlots.get(profile.id)}
            selected={profile.id === selectedId} bulkMode={bulkMode}
            bulkSelected={Boolean(bulkSelectedIds?.has(profile.id))}
            actions={actions} onSelect={onSelect} />
        ))}
      </>
    )
  }

  const draggingProfile = drag.draggingId
    ? allProfiles.find(p => p.id === drag.draggingId)
    : undefined
  const showUngroupDrop = canDrag && Boolean(draggingProfile?.folder && folders.some(f => f.id === draggingProfile.folder))

  return (
    <div
      data-drop-zone="profiles-list"
      onDragEnter={canDrag ? drag.onDragEnter(UNGROUPED_DROP, false) : undefined}
      onDragOver={canDrag ? drag.onDragOver(UNGROUPED_DROP, false) : undefined}
      onDragLeave={canDrag ? drag.onDragLeave(UNGROUPED_DROP) : undefined}
      onDrop={canDrag ? drag.onDrop(null, false) : undefined}
      className="flex min-h-full flex-1 flex-col gap-0.5"
    >
      {groups.map(group => (
        group.kind === 'ungrouped' ? (
          <UngroupedList key={group.key} items={group.items}
            profileSlots={profileSlots} selectedId={selectedId}
            bulkMode={bulkMode} bulkSelectedIds={bulkSelectedIds}
            drag={drag} actions={actions} onSelect={onSelect} />
        ) : (
          <CollapsibleGroupSection key={group.key} group={group} collapsed={collapsed}
            profileSlots={profileSlots} selectedId={selectedId}
            bulkMode={bulkMode} bulkSelectedIds={bulkSelectedIds}
            drag={drag} actions={actions} onToggleGroup={onToggleGroup} onSelect={onSelect} />
        )
      ))}
      {showUngroupDrop ? (
        <div
          data-drop-zone="ungrouped"
          onDragEnter={drag.onDragEnter(UNGROUPED_DROP, true)}
          onDragOver={drag.onDragOver(UNGROUPED_DROP, true)}
          onDrop={drag.onDrop(null, true)}
          className={cn(
            'mt-1.5 flex h-8 items-center justify-center rounded-md border border-dashed border-input px-2 text-2xs text-sidebar-muted-foreground transition-colors duration-hover',
            drag.dropTarget === UNGROUPED_DROP && 'bg-accent/60 text-sidebar-foreground',
          )}
        >
          {t('Drop here to remove from folder')}
        </div>
      ) : null}
    </div>
  )
}

function UngroupedList({ items, profileSlots, selectedId, bulkMode, bulkSelectedIds, drag, actions, onSelect }: {
  items: readonly ProfileSummary[]
  profileSlots: ReadonlyMap<string, number>
  selectedId: string | null
  bulkMode: boolean
  bulkSelectedIds?: ReadonlySet<string>
  drag: DragHandlers
  actions: SidebarRowActions
  onSelect: (profile: ProfileSummary, event: MouseEvent<HTMLButtonElement>) => void
}) {
  return (
    <div
      data-drop-zone="ungrouped-list"
      onDragEnter={drag.onDragEnter(UNGROUPED_DROP, true)}
      onDragOver={drag.onDragOver(UNGROUPED_DROP, true)}
      onDrop={drag.onDrop(null, true)}
      className={cn(
        'flex flex-col gap-0.5 rounded-md transition-colors duration-hover',
        drag.dropTarget === UNGROUPED_DROP && 'bg-accent/60',
      )}
    >
      {items.map(profile => (
        <SidebarProfileRow key={profile.id} profile={profile} slot={profileSlots.get(profile.id)}
          selected={profile.id === selectedId} bulkMode={bulkMode}
          bulkSelected={Boolean(bulkSelectedIds?.has(profile.id))}
          dragging={drag.draggingId === profile.id}
          actions={actions} onSelect={onSelect} dragProps={drag.rowProps(profile)} />
      ))}
    </div>
  )
}

function CollapsibleGroupSection({
  group, collapsed, profileSlots, selectedId, bulkMode, bulkSelectedIds, drag, actions, onToggleGroup, onSelect,
}: {
  group: ProfileGroup
  collapsed: ReadonlySet<string>
  profileSlots: ReadonlyMap<string, number>
  selectedId: string | null
  bulkMode: boolean
  bulkSelectedIds?: ReadonlySet<string>
  drag: DragHandlers
  actions: SidebarRowActions
  onToggleGroup: (key: string) => void
  onSelect: (profile: ProfileSummary, event: MouseEvent<HTMLButtonElement>) => void
}) {
  const [menuOpen, setMenuOpen] = useState(false)
  const folder = group.folder
  const collapseKey = folder ? folder.id : group.key
  const isCollapsed = collapsed.has(collapseKey)
  const isOver = folder ? drag.dropTarget === folder.id : false

  return (
    <div
      data-drop-folder-id={folder?.id}
      onDragEnter={folder ? drag.onDragEnter(folder.id, true) : undefined}
      onDragOver={folder ? drag.onDragOver(folder.id, true) : undefined}
      onDragLeave={folder ? drag.onDragLeave(folder.id) : undefined}
      onDrop={folder ? drag.onDrop(folder.id, true) : undefined}
      className={cn(
        'flex flex-col rounded-md transition-colors duration-hover',
        isOver && 'bg-accent/60 hairline-strong',
      )}
    >
      <div
        data-folder-id={folder?.id}
        data-menu-open={menuOpen ? '' : undefined}
        className="group/folder relative flex h-8 items-center rounded-md hover:bg-sidebar-row-hover data-[menu-open]:bg-sidebar-row-hover"
      >
        <SidebarMenuButton
          size="default"
          variant="plain"
          data-keep-menu=""
          aria-expanded={!isCollapsed}
          onClick={() => onToggleGroup(collapseKey)}
          className={cn(
            'h-8 min-w-0 flex-1 bg-transparent px-2 hover:bg-transparent active:bg-transparent',
            folder ? 'pe-7' : 'pe-2',
          )}
        >
          <GroupLeading group={group} open={!isCollapsed} />
          <span className="min-w-0 flex-1 truncate text-sm font-medium text-sidebar-foreground/90">
            <VisibleText text={group.label} />
          </span>
          {!folder ? (
            <span className="shrink-0 text-2xs tabular-nums text-sidebar-muted-foreground/80">{group.items.length}</span>
          ) : null}
        </SidebarMenuButton>
        {folder ? (
          <FolderTrailingActions
            count={group.items.length}
            menuOpen={menuOpen}
            onMenuOpenChange={setMenuOpen}
            onEdit={() => actions.onEditFolder(folder)}
            onDelete={() => actions.onDeleteFolder(folder)}
          />
        ) : null}
      </div>
      <div
        aria-hidden={isCollapsed || undefined}
        inert={isCollapsed || undefined}
        className={cn(
          'grid transition-[grid-template-rows,opacity] duration-popup ease-out motion-reduce:transition-none',
          isCollapsed ? 'pointer-events-none grid-rows-[0fr] opacity-0' : 'grid-rows-[1fr] opacity-100',
        )}
      >
        <div className="min-h-0 overflow-hidden">
          {group.items.length > 0 ? (
            <div className="flex flex-col gap-0.5 pt-0.5 ps-5">
              {group.items.map(profile => (
                <SidebarProfileRow key={profile.id} profile={profile} slot={profileSlots.get(profile.id)}
                  selected={profile.id === selectedId} bulkMode={bulkMode}
                  bulkSelected={Boolean(bulkSelectedIds?.has(profile.id))}
                  dragging={drag.draggingId === profile.id}
                  actions={actions} onSelect={onSelect} dragProps={drag.rowProps(profile)} />
              ))}
            </div>
          ) : (
            <div className="px-2 py-1 ps-6 text-2xs text-sidebar-muted-foreground">{t('Empty folder')}</div>
          )}
        </div>
      </div>
    </div>
  )
}

function FolderTrailingActions({ count, menuOpen, onMenuOpenChange, onEdit, onDelete }: {
  count: number
  menuOpen: boolean
  onMenuOpenChange: (open: boolean) => void
  onEdit: () => void
  onDelete: () => void
}) {
  return (
    <>
      <span
        aria-hidden
        className={cn(
          'pointer-events-none absolute right-2 top-1/2 -translate-y-1/2 text-2xs tabular-nums text-sidebar-muted-foreground/80 transition-opacity duration-hover',
          'group-hover/folder:opacity-0 group-focus-within/folder:opacity-0 group-data-[menu-open]/folder:opacity-0',
        )}
      >
        {count}
      </span>
      <div
        className={cn(
          'absolute right-0.5 top-1/2 flex -translate-y-1/2 items-center transition-opacity duration-hover',
          menuOpen
            ? 'opacity-100'
            : 'pointer-events-none opacity-0 group-hover/folder:pointer-events-auto group-hover/folder:opacity-100 group-focus-within/folder:pointer-events-auto group-focus-within/folder:opacity-100',
        )}
      >
        <Menu onOpenChange={onMenuOpenChange}>
          <MenuTrigger
            render={(
              <SidebarMenuButton
                size="icon"
                variant="quiet"
                type="button"
                data-keep-menu=""
                aria-label={t('Folder actions')}
                className="size-6 shrink-0"
                onClick={e => e.stopPropagation()}
              >
                <MoreHorizontalIcon aria-hidden className="size-3.5" />
              </SidebarMenuButton>
            )}
          />
          <MenuPopup align="end">
            <MenuItem onClick={onEdit}>
              <PencilIcon aria-hidden />
              <span>{t('Rename')}</span>
            </MenuItem>
            <MenuItem variant="destructive" onClick={onDelete}>
              <Trash2Icon aria-hidden />
              <span>{t('Delete…')}</span>
            </MenuItem>
          </MenuPopup>
        </Menu>
      </div>
    </>
  )
}

function GroupLeading({ group, open }: { group: ProfileGroup; open: boolean }) {
  if (group.folder) {
    const Icon = open ? FolderOpenIcon : FolderIcon
    return (
      <span aria-hidden className={cn('flex shrink-0', folderIconColorClass(group.folder.color))}>
        <Icon className="size-4" />
      </span>
    )
  }
  if (group.kind === 'status') return <Dot tone={group.statusKind === 'running' ? 'ok' : 'off'} />
  if (group.kind === 'location') {
    return group.locationKind === 'server'
      ? <ServerIcon aria-hidden className="size-4 shrink-0" />
      : <LaptopIcon aria-hidden className="size-4 shrink-0" />
  }
  return null
}
