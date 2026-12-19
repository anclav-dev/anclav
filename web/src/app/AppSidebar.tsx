/* The app's persistent sidebar: always shows Overview on top, Profiles &
   Folders in the middle (for 1-click profile switching from anywhere), and
   Search ⌘K + Settings at the bottom. The 44 px top header clears macOS
   traffic lights and hosts the `anclav` wordmark, collapse toggle, and quiet
   «+» (New profile) on one clean row (windowed and fullscreen).

   Collapsed (like Claude): not in the grid; `peek` — slid out over the page
   while the mouse is over it. In Settings on a window up to ~1440 px it folds
   to a rail of icons by itself (`features/sidebar-rail`).

   In a narrow window (≤900 px) the panel is a menu behind a button in a thin
   strip at the top, like T3 on a phone. The menu slides in from the left over
   the page, with the same whole panel inside; picking an item, clicking
   outside and Esc close it. */
import { useEffect, useState, useSyncExternalStore } from 'react'
import type { ReactNode } from 'react'
import { ArrowRightLeftIcon, BoxesIcon, MenuIcon, PlusIcon, SearchIcon, XIcon } from 'lucide-react'

import { NARROW_MAX_WIDTH, SidebarRail, useSidebarLook, type RailItem } from '~/features/sidebar-rail'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { isMacPlatform, shortcutLabel } from '~/shared/lib/keybindings'
import { SIDEBAR } from '~/shared/lib/panel-size'
import { useKeybindings } from '~/shared/lib/use-keybindings'
import { Badge } from '~/shared/ui/badge'
import { Button, IconButton } from '~/shared/ui/button'
import { Dot } from '~/shared/ui/dot'
import { ShortcutHint } from '~/shared/ui/shortcut-hint'
import { SidebarMenuButton } from '~/shared/ui/sidebar'
import { WordmarkButton } from '~/shared/ui/wordmark'

import { AccountMenu } from './AccountMenu'
import { PanelEdge } from './PanelEdge'
import { SidebarHostPressure, SidebarHostPressureRailButton } from './SidebarHostPressure'
import { SidebarImageUpdateButton, SidebarImageUpdateRailButton } from './SidebarImageUpdateButton'
import { SidebarToggle } from './SidebarToggle'
import { SidebarUpdateButton, SidebarUpdateRailButton } from './SidebarUpdateButton'
import type { Tab, TabItem } from './tabs'
import { Hint } from '~/shared/ui/hint'

const NARROW_MEDIA = `(max-width: ${NARROW_MAX_WIDTH}px)`

function useNarrowWindow(): boolean {
  return useSyncExternalStore(
    notify => {
      const query = window.matchMedia?.(NARROW_MEDIA)
      query?.addEventListener('change', notify)
      return () => query?.removeEventListener('change', notify)
    },
    () => Boolean(window.matchMedia?.(NARROW_MEDIA).matches),
    () => false,
  )
}

export function AppSidebar({ tab, selectedTab, mainTabs, bottomTabs, list, onPick, onStep, onHome,
  onNewProfile, onSwitcher, onSelectProfile, pendingTransferCount = 0, onOpenTransfer, collapsed = false, peek = false,
  onToggleCollapsed, onPeekEnd }: {
  /** The open section: tabs for the screen reader and keyboard are based on it. */
  tab: Tab
  /** The highlighted section: with a profile open, none is. */
  selectedTab: Tab | null
  mainTabs: TabItem[]
  /** In the bottom row's menu. */
  bottomTabs: TabItem[]
  /** The profiles (`ProfilesSection`). */
  list: ReactNode
  onPick: (t: TabItem) => void
  /** Arrow navigation: only switch the section, no side effects. */
  onStep: (id: Tab) => void
  /** The wordmark: the Overview. */
  onHome: () => void
  /** Quiet «+» button in the 40 px sidebar header. */
  onNewProfile?: () => void
  /** «Search ⌘K» row above Settings, opening the Spotlight switcher. */
  onSwitcher?: () => void
  /** Opens a profile directly (e.g. from the host pressure popover). */
  onSelectProfile?: (id: string) => void
  /** Staged browser session transfers waiting for review (hidden at 0). */
  pendingTransferCount?: number
  onOpenTransfer?: () => void
  collapsed?: boolean
  peek?: boolean
  onToggleCollapsed?: () => void
  onPeekEnd?: () => void
}) {
  // Menu in a narrow window: whether it is open.
  const [menu, setMenu] = useState(false)
  const narrow = useNarrowWindow()
  const { bindings } = useKeybindings()
  const searchKey = shortcutLabel(bindings['switcher.open'] || 'mod+k', isMacPlatform())
  useEffect(() => {
    if (!menu) return
    const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape') setMenu(false) }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [menu])
  // Any choice in the menu closes it (a profile, a section), except collapsible folder toggles.
  const closeAfter = (e: React.MouseEvent) => {
    const target = e.target as HTMLElement
    if (target.closest('[data-keep-menu]')) return
    if (target.closest('button, a, [role="tab"], [role="option"]')) setMenu(false)
  }
  const { look, unfold } = useSidebarLook(collapsed, tab === 'settings')
  if (look === 'rail') {
    return (
      <FoldedSidebar
        {...{ mainTabs, bottomTabs, selectedTab, onPick, onHome, onSwitcher, onSelectProfile, pendingTransferCount, onOpenTransfer }}
        onUnfold={unfold}
      />
    )
  }
  return (
    <aside data-app-sidebar data-sidebar-peek={collapsed && peek ? '' : undefined} aria-label={t('Sidebar')}
      onMouseLeave={peek ? onPeekEnd : undefined}
      className={cn('min-w-0 bg-sidebar text-sidebar-foreground narrow:sticky narrow:top-0 narrow:z-sidebar narrow:border-b narrow:border-sidebar-border',
        collapsed && !peek && 'min-[901px]:hidden',
        collapsed && peek && 'min-[901px]:border-r min-[901px]:border-sidebar-border min-[901px]:fixed min-[901px]:inset-y-0 min-[901px]:left-0 min-[901px]:z-dialog min-[901px]:w-(--app-sidebar-width,236px) min-[901px]:shadow-popup min-[901px]:animate-drawer-in-left motion-reduce:animate-none')}>
      <NarrowHeaderBar
        menu={menu}
        pendingTransferCount={pendingTransferCount}
        onOpenMenu={() => setMenu(true)}
        onHome={onHome}
      />
      {menu ? (
        <div aria-hidden="true" onClick={() => setMenu(false)}
          className="fixed inset-0 z-dialog hidden bg-background/64 transition-opacity duration-popup starting:opacity-0 narrow:block" />
      ) : null}
      {/* The panel column stretches the full height and only its content
          sticks; its own compositor layer (`will-change`), so a sticky block
          is not repainted on every scroll frame. */}
      <div onClick={closeAfter} inert={(narrow && !menu) || undefined}
        className={cn('sticky top-0 flex h-full flex-col px-(--sidebar-content-inset) pt-0 pb-(--sidebar-content-inset) will-change-transform',
          'narrow:fixed narrow:inset-y-0 narrow:start-0 narrow:z-dialog narrow:h-dvh narrow:w-[min(18rem,85vw)] narrow:overflow-y-auto narrow:border-e narrow:border-sidebar-border narrow:bg-sidebar narrow:pt-3 narrow:transition-transform narrow:duration-surface narrow:ease-drawer motion-reduce:narrow:transition-none',
          menu ? 'narrow:translate-x-0' : 'narrow:-translate-x-full narrow:pointer-events-none')}>
        <div className="hidden justify-end pb-1 narrow:flex">
          <IconButton variant="ghost" size="icon-sm" label={t('Close the menu')} onClick={() => setMenu(false)}>
            <XIcon aria-hidden="true" />
          </IconButton>
        </div>
        <SidebarHeader
          collapsed={collapsed}
          onHome={onHome}
          onNewProfile={onNewProfile}
          onToggleCollapsed={onToggleCollapsed}
        />

        <MainNav {...{ tab, selectedTab, mainTabs, onPick, onStep }} />
        {list}

        <SidebarFooter
          bottomTabs={bottomTabs}
          selectedTab={selectedTab}
          searchKey={searchKey}
          pendingTransferCount={pendingTransferCount}
          onSwitcher={onSwitcher}
          onSelectProfile={onSelectProfile ? id => { setMenu(false); onSelectProfile(id) } : undefined}
          onOpenTransfer={onOpenTransfer}
          onPick={onPick}
        />
        {collapsed ? null : <PanelEdge panel={SIDEBAR} side="end" label={t('Sidebar width')} className="narrow:hidden" />}
      </div>
    </aside>
  )
}

function SidebarHeader({
  collapsed,
  onHome,
  onNewProfile,
  onToggleCollapsed,
}: {
  collapsed: boolean
  onHome: () => void
  onNewProfile?: () => void
  onToggleCollapsed?: () => void
}) {
  return (
    <div data-desktop-titlebar data-tauri-drag-region
      className="flex h-(--workspace-topbar-height) min-w-0 shrink-0 items-center justify-between gap-2 ps-(--sidebar-row-content-inset) pe-0.5">
      <div data-desktop-titlebar-brand className="flex min-w-0 shrink-0 items-center gap-2">
        {onToggleCollapsed ? (
          <span className="shrink-0 narrow:hidden">
            <SidebarToggle size="icon-xs" collapsed={collapsed} onToggle={onToggleCollapsed} />
          </span>
        ) : null}
        <WordmarkButton size={16} label={t('anclav — overview')} onClick={onHome} />
      </div>
      <div data-desktop-titlebar-actions className="flex shrink-0 items-center gap-0.5">
        {onNewProfile ? (
          <IconButton label={t('New profile')} hint={t('A new profile with its own isolated machine')} action="profile.new"
            size="icon-xs" variant="ghost-muted" onClick={onNewProfile}>
            <PlusIcon aria-hidden />
            <ShortcutHint action="profile.new" placement="overlay-bottom-end" />
          </IconButton>
        ) : null}
      </div>
    </div>
  )
}

function NarrowHeaderBar({
  menu,
  pendingTransferCount,
  onOpenMenu,
  onHome,
}: {
  menu: boolean
  pendingTransferCount: number
  onOpenMenu: () => void
  onHome: () => void
}) {
  return (
    <div data-desktop-narrow-bar data-tauri-drag-region className="hidden h-(--workspace-topbar-height) items-center gap-2 px-3 narrow:flex">
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label={pendingTransferCount > 0 ? `${t('Menu')} · ${t('Session transfer')} (${pendingTransferCount})` : t('Menu')}
        aria-expanded={menu}
        onClick={onOpenMenu}
      >
        <MenuIcon aria-hidden="true" />
        {pendingTransferCount > 0 ? (
          <Dot tone="attention" aria-hidden data-narrow-menu-attention className="absolute top-1.5 right-1.5" />
        ) : null}
      </Button>
      <WordmarkButton size={15} label={t('anclav — overview')} onClick={onHome} />
    </div>
  )
}

function SidebarFooter({
  bottomTabs,
  selectedTab,
  searchKey,
  pendingTransferCount,
  onSwitcher,
  onSelectProfile,
  onOpenTransfer,
  onPick,
}: {
  bottomTabs: TabItem[]
  selectedTab: Tab | null
  searchKey: string
  pendingTransferCount: number
  onSwitcher?: () => void
  onSelectProfile?: (id: string) => void
  onOpenTransfer?: () => void
  onPick: (t: TabItem) => void
}) {
  return (
    <div className="mt-2 flex flex-col gap-0.5 border-t border-sidebar-border pt-2">
      <SidebarHostPressure onSelectProfile={onSelectProfile} />
      <SidebarUpdateButton />
      <SidebarImageUpdateButton />
      {onSwitcher ? (
        <Hint side="right" text={t('Find a profile by name, folder or tag')}>
          <SidebarMenuButton className="relative" onClick={onSwitcher}>
            <SearchIcon aria-hidden />
            <span className="min-w-0 flex-1 truncate">{t('Search')}</span>
            <span aria-hidden className="shrink-0 font-mono text-2xs text-sidebar-muted-foreground/80">
              {searchKey}
            </span>
          </SidebarMenuButton>
        </Hint>
      ) : null}
      {pendingTransferCount > 0 && onOpenTransfer ? (
        <Hint side="right" text={t('Logins from your own browser wait to be imported')}>
          <SidebarMenuButton data-pending-transfer onClick={onOpenTransfer}>
            <Dot tone="attention" aria-hidden />
            <ArrowRightLeftIcon aria-hidden />
            <span className="min-w-0 flex-1 truncate">{t('Session transfer')}</span>
            <Badge size="sm" variant="secondary" className="shrink-0 tabular-nums">
              {pendingTransferCount}
            </Badge>
          </SidebarMenuButton>
        </Hint>
      ) : null}
      <AccountMenu items={bottomTabs} selectedTab={selectedTab} onPick={onPick} />
    </div>
  )
}

/** The app's own places above the profile list (the Overview). */
function MainNav({ tab, selectedTab, mainTabs, onPick, onStep }: {
  tab: Tab
  selectedTab: Tab | null
  mainTabs: TabItem[]
  onPick: (t: TabItem) => void
  onStep: (id: Tab) => void
}) {
  return (
    <nav role="tablist" aria-label={t('Sections')} className="flex flex-col gap-1">
      {mainTabs.map(item => (
        <Hint key={item.id} side="right" text={item.hint} action={item.action}>
        <SidebarMenuButton id={`tab-${item.id}`} role="tab" aria-selected={tab === item.id}
          tabIndex={tab === item.id ? 0 : -1}
          isActive={selectedTab === item.id}
          onClick={() => onPick(item)}
          onKeyDown={e => {
            if (!['ArrowDown', 'ArrowUp', 'ArrowRight', 'ArrowLeft'].includes(e.key)) return
            e.preventDefault()
            // Over the VISIBLE tabs, by the same rule that draws them.
            const i = mainTabs.findIndex(x => x.id === tab)
            const step = e.key === 'ArrowDown' || e.key === 'ArrowRight' ? 1 : mainTabs.length - 1
            const next = mainTabs[(Math.max(i, 0) + step) % mainTabs.length]
            onStep(next.id)
            document.getElementById(`tab-${next.id}`)?.focus()
          }}>
          <item.icon aria-hidden />
          <span>{item.label}</span>
        </SidebarMenuButton>
        </Hint>
      ))}
    </nav>
  )
}

/** The sidebar folded to icons (`features/sidebar-rail`): Settings on a window
 *  up to ~1440 px. The App frame gives it a 56 px column (`data-sidebar-look`). */
function FoldedSidebar({ mainTabs, bottomTabs, selectedTab, onPick, onHome, onSwitcher, onSelectProfile, pendingTransferCount,
  onOpenTransfer, onUnfold }: {
  mainTabs: TabItem[]
  bottomTabs: TabItem[]
  selectedTab: Tab | null
  onPick: (t: TabItem) => void
  onHome: () => void
  onSwitcher?: () => void
  onSelectProfile?: (id: string) => void
  pendingTransferCount: number
  onOpenTransfer?: () => void
  onUnfold: () => void
}) {
  const items: RailItem[] = mainTabs.map(item => ({
    id: `tab-${item.id}`, label: item.label, icon: <item.icon aria-hidden />, active: selectedTab === item.id,
    hint: item.hint, action: item.action, onClick: () => onPick(item),
  }))
  const searchItem: RailItem | undefined = onSwitcher
    ? { label: t('Search'), hint: t('Find a profile by name, folder or tag'), action: 'switcher.open', icon: <SearchIcon aria-hidden />, onClick: onSwitcher }
    : undefined
  const transferItem: RailItem | undefined = pendingTransferCount > 0 && onOpenTransfer
    ? {
        label: `${t('Session transfer')} (${pendingTransferCount})`,
        hint: t('Logins from your own browser wait to be imported'),
        icon: (
          <span className="relative inline-flex items-center justify-center">
            <ArrowRightLeftIcon aria-hidden />
            <Dot tone="attention" aria-hidden className="absolute -top-0.5 -right-0.5" />
          </span>
        ),
        onClick: onOpenTransfer,
      }
    : undefined
  return (
    <aside data-app-sidebar data-sidebar-look="rail" aria-label={t('Sidebar')}
      className="min-w-0 bg-sidebar text-sidebar-foreground">
      <SidebarRail home={<WordmarkButton markOnly label={t('anclav — overview')} onClick={onHome} />} items={items}
        list={{ label: t('Profiles'), icon: <BoxesIcon aria-hidden /> }}
        update={<><SidebarHostPressureRailButton onSelectProfile={onSelectProfile} /><SidebarUpdateRailButton onUnfold={onUnfold} /><SidebarImageUpdateRailButton onUnfold={onUnfold} /></>}
        search={searchItem}
        transfer={transferItem}
        onUnfold={onUnfold}
        account={<AccountMenu compact items={bottomTabs} selectedTab={selectedTab} onPick={onPick} />} />
    </aside>
  )
}
