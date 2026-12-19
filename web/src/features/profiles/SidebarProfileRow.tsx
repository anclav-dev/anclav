/* One profile row in the sidebar list: custom bare SVG glyph + status dot,
   truncated name, subtle pinned indicator when not hovered, and a trailing
   hover overflow menu (`ProfileActionMenu`) with zero layout shift. */
import { useRef, useState, type DragEvent, type MouseEvent } from 'react'
import { MoreHorizontalIcon, PinIcon, ServerIcon } from 'lucide-react'

import type { ProfileFolder, ProfileSummary } from '~/shared/api'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { stateHint, stateTone, stateWord } from '~/shared/profile-words'
import { CheckboxMark } from '~/shared/ui/checkbox'
import { Dot } from '~/shared/ui/dot'
import { ProfileGlyph } from '~/shared/ui/profile-glyph'
import { ShortcutHint } from '~/shared/ui/shortcut-hint'
import { SidebarMenuButton } from '~/shared/ui/sidebar'

import { ProfileActionMenu } from './ProfileRowMenu'
import { FullText, Hint } from '~/shared/ui/hint'

export type RowDragProps = {
  draggable: boolean
  onDragStart: (e: DragEvent) => void
  onDragEnd: () => void
}

export type SidebarRowActions = {
  pinned: ReadonlySet<string>
  folders: readonly ProfileFolder[]
  onSelectMultiple?: (profileId: string) => void
  onTogglePin: (profileId: string) => void
  onRenameProfile: (profile: ProfileSummary) => void
  onCloneProfile?: (profile: ProfileSummary) => void
  onEditAppearance: (profile: ProfileSummary, anchor: HTMLElement | null) => void
  onCreateFolder: (moveProfileId?: string | string[]) => void
  onDeleteProfile: (profile: ProfileSummary) => void
  onEditFolder: (folder: ProfileFolder) => void
  onDeleteFolder: (folder: ProfileFolder) => void
}

type SidebarProfileRowProps = {
  profile: ProfileSummary
  slot?: number
  selected: boolean
  bulkMode?: boolean
  bulkSelected?: boolean
  dragging?: boolean
  actions: SidebarRowActions
  onSelect: (profile: ProfileSummary, event: MouseEvent<HTMLButtonElement>) => void
  dragProps?: RowDragProps
}

export function SidebarProfileRow({
  profile, slot, selected, bulkMode = false, bulkSelected = false, dragging = false, actions, onSelect, dragProps,
}: SidebarProfileRowProps) {
  const [menuOpen, setMenuOpen] = useState(false)
  const menuBtnRef = useRef<HTMLButtonElement>(null)
  const isPinned = actions.pinned.has(profile.id)

  return (
    <div
      data-profile-id={profile.id}
      data-bulk-selected={bulkSelected ? '' : undefined}
      data-menu-open={menuOpen ? '' : undefined}
      {...(!bulkMode && !menuOpen ? dragProps : undefined)}
      className={cn(
        'group/row relative flex select-none items-center rounded-md border transition-colors duration-hover',
        bulkSelected
          ? 'border-foreground/32 bg-sidebar-row-selected'
          : selected
            ? 'border-transparent bg-sidebar-row-selected'
            : 'border-transparent hover:bg-sidebar-row-hover data-[menu-open]:bg-sidebar-row-hover',
        dragging && 'opacity-50',
      )}
    >
      <SidebarMenuButton
        className={cn(
          'min-w-0 flex-1 bg-transparent hover:bg-transparent active:bg-transparent data-[active=true]:bg-transparent',
          bulkMode ? 'pe-2' : 'pe-7',
        )}
        isActive={selected || bulkSelected}
        aria-current={!bulkMode && selected ? 'page' : undefined}
        aria-pressed={bulkMode ? bulkSelected : undefined}
        onClick={e => onSelect(profile, e)}
        aria-label={[profile.name, stateWord(profile.state, profile), profile.browserWaiting ? t('A page waits in its browser') : null,
          profile.state === 'running' && profile.imageOlder ? t('Machine update available') : null]
          .filter(Boolean).join(', ')}
      >
        {bulkMode ? <CheckboxMark checked={bulkSelected} /> : null}
        <span className="relative flex shrink-0">
          <ProfileGlyph icon={profile.icon} color={profile.color} className="size-4" />
          <Dot tone={stateTone(profile.state, profile.exitDown, profile.imageOlder)}
            hint={stateHint(profile.state, profile.exitDown, profile.imageOlder, profile)} className="absolute -right-0.5 -bottom-0.5" />
        </span>
        <FullText text={profile.name} className="flex-1" side="right" />
        {profile.location === 'server' ? (
          <Hint side="right" text={profile.runtimeMode === 'direct_host' ? t('Direct VPS') : t('Remote server')}>
            <span data-sidebar-server-mark className="inline-flex shrink-0 items-center text-sidebar-muted-foreground">
              <ServerIcon aria-hidden className="size-3.5 shrink-0" />
            </span>
          </Hint>
        ) : null}
        {profile.browserWaiting ? <Dot tone="attention" aria-hidden hint={t('A page waits for you in this profile\'s browser')} /> : null}
        {!bulkMode && slot !== undefined ? <ShortcutHint shortcut={`mod+${slot}`} placement="overlay-right" /> : null}
      </SidebarMenuButton>
      {!bulkMode && isPinned ? (
        <span
          aria-hidden
          className={cn(
            'pointer-events-none absolute right-2 top-1/2 flex -translate-y-1/2 items-center text-sidebar-muted-foreground/80 transition-opacity duration-hover',
            'group-hover/row:opacity-0 group-focus-within/row:opacity-0 group-data-[menu-open]/row:opacity-0',
          )}
        >
          <PinIcon className="size-3" />
        </span>
      ) : null}
      {!bulkMode ? (
        <div
          className={cn(
            'absolute right-0.5 top-1/2 flex -translate-y-1/2 items-center transition-opacity duration-hover',
            menuOpen
              ? 'opacity-100'
              : 'pointer-events-none opacity-0 group-hover/row:pointer-events-auto group-hover/row:opacity-100 group-focus-within/row:pointer-events-auto group-focus-within/row:opacity-100',
          )}
        >
          <ProfileActionMenu
            profile={profile}
            folders={actions.folders}
            pinned={isPinned}
            align="end"
            side="bottom"
            onOpenChange={setMenuOpen}
            onSelectMultiple={actions.onSelectMultiple ? () => actions.onSelectMultiple?.(profile.id) : undefined}
            onTogglePin={() => actions.onTogglePin(profile.id)}
            onRename={() => actions.onRenameProfile(profile)}
            onClone={actions.onCloneProfile ? () => actions.onCloneProfile?.(profile) : undefined}
            onEditAppearance={() => actions.onEditAppearance(profile, menuBtnRef.current)}
            onCreateFolder={() => actions.onCreateFolder(profile.id)}
            onDelete={() => actions.onDeleteProfile(profile)}
            trigger={(
              <SidebarMenuButton
                ref={menuBtnRef}
                size="icon"
                variant="quiet"
                type="button"
                aria-label={t('Profile actions')}
                className="size-6 shrink-0"
                onClick={e => e.stopPropagation()}
              >
                <MoreHorizontalIcon aria-hidden className="size-3.5" />
              </SidebarMenuButton>
            )}
          />
        </div>
      ) : null}
    </div>
  )
}
