/* Unified Profile Settings («Slide-Over Drawer (~544px) → Full Screen»):
   - Every section opened from `ControlHub` opens uniformly in the right-side
     Peek Slide-Over Drawer (`w-[min(34rem,100%)]`, subtle click-away scrim).
   - Clicking `Expand` (or `Configure` in `ProfileTopBar`) expands the panel to
     100% width with a compact horizontal top tab strip (`← Back to hub`,
     applicable Profile & active Module tabs, `Dock as drawer`, `Close`) — zero
     double vertical sidebars.
   - Keeps one stable DOM tree across Expand ↔ Dock so `{children}` never
     unmount or lose local form state.
   - Synchronously resets scroll position on section switch before Spotlight,
     and guards Escape against `[hidden]`, `TerminalDrawer`, and open popups. */
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import {
  ArrowLeftIcon, BlocksIcon, BotIcon, CableIcon, CheckIcon, ChevronDownIcon, CompassIcon, GaugeIcon,
  HammerIcon, KeyRoundIcon, Maximize2Icon, Minimize2Icon, MonitorIcon, RouteIcon, XIcon,
} from 'lucide-react'

import type { ProfileDetail } from '~/shared/api'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { Button, IconButton } from '~/shared/ui/button'
import { Menu, MenuItem, MenuPopup, MenuTrigger } from '~/shared/ui/menu'

import { isWideProfileSettingsView, sidebarViewOf, type ProfileView } from './profile-view'
import {
  profileModulesOf, SECTION_ICON, SECTION_LABEL, showsHostBuildSetting, type SectionIcon,
} from './sections'

type TabItem = {
  id: ProfileView
  label: string
  icon: SectionIcon
}

const NESTED_POPUP_SELECTOR = [
  '[data-slot="dialog-popup"]',
  '[data-slot="alert-dialog-popup"]',
  '[data-slot="menu-popup"]',
  '[data-slot="popover-popup"]',
  '[data-slot="select-popup"]',
  '[data-slot="combobox-popup"]',
].join(', ')

function hasOpenNestedPopup(): boolean {
  if (typeof document === 'undefined') return false
  const nodes = document.querySelectorAll(NESTED_POPUP_SELECTOR)
  for (const el of nodes) {
    if (!el.hasAttribute('data-closed') && !el.hasAttribute('hidden')) return true
  }
  return false
}

function settingsHeaderTitle(view: ProfileView): string {
  if (view === 'browser') return t('Isolated Browser')
  if (view === 'device') return t('Device Identity')
  if (view === 'modules') return t('Manage modules')
  return SECTION_LABEL[view]
}

function fullScreenTabs(profile: ProfileDetail): readonly TabItem[] {
  const modules = profileModulesOf(profile)
  const isDirectHost = profile.runtimeMode === 'direct_host'
  const items: TabItem[] = [
    { id: 'network', label: t('Network'), icon: RouteIcon },
    { id: 'system', label: t('System'), icon: GaugeIcon },
  ]
  if (profile.location === 'local' || isDirectHost) {
    items.push({ id: 'ports', label: t('Ports'), icon: CableIcon })
  }
  if (!isDirectHost && showsHostBuildSetting(profile)) {
    items.push({ id: 'host-build', label: t('Host build'), icon: HammerIcon })
  }
  if (modules.agentsEnabled) items.push({ id: 'providers', label: t('AI Agents'), icon: BotIcon })
  if (modules.browserEnabled) items.push({ id: 'browser', label: t('Browser'), icon: CompassIcon })
  if (modules.vaultEnabled) items.push({ id: 'vault', label: t('Vault'), icon: KeyRoundIcon })
  if (!isDirectHost && modules.personaEnabled) items.push({ id: 'device', label: t('Device Identity'), icon: MonitorIcon })
  items.push({ id: 'modules', label: t('Modules'), icon: BlocksIcon })
  return items
}

function DrawerSectionSwitcher({
  icon: Icon,
  title,
  sections,
  highlighted,
  onSelect,
}: {
  icon: SectionIcon
  title: string
  sections: readonly TabItem[]
  highlighted: ProfileView | null
  onSelect: (next: ProfileView) => void
}) {
  return (
    <Menu>
      <MenuTrigger
        render={(
          <Button
            data-profile-settings-switcher
            size="sm"
            variant="ghost"
            className="-ms-2 min-w-0 max-w-full shrink gap-1.5 px-2 text-sm font-medium text-foreground"
          />
        )}
      >
        <Icon aria-hidden className="size-4 shrink-0 text-muted-foreground" />
        <span className="truncate">{title}</span>
        <ChevronDownIcon aria-hidden className="size-3.5 shrink-0 text-muted-foreground" />
      </MenuTrigger>
      <MenuPopup align="start">
        {sections.map(item => {
          const ItemIcon = item.icon
          const active = item.id === highlighted
          const label = item.id === 'modules' ? t('Manage modules') : item.label
          return (
            <MenuItem
              key={item.id}
              data-profile-settings-menu-item={item.id}
              data-active={active ? '' : undefined}
              onClick={() => onSelect(item.id)}
            >
              <ItemIcon aria-hidden />
              <span className="min-w-0 flex-1 truncate">{label}</span>
              {active ? <CheckIcon aria-hidden className="ms-2 size-3.5 shrink-0 text-muted-foreground" /> : null}
            </MenuItem>
          )
        })}
      </MenuPopup>
    </Menu>
  )
}

function ProfileSettingsHeader({
  profile,
  view,
  expanded,
  onSelect,
  onToggleExpand,
  onClose,
}: {
  profile: ProfileDetail
  view: ProfileView
  expanded: boolean
  onSelect: (next: ProfileView) => void
  onToggleExpand: () => void
  onClose: () => void
}) {
  const Icon = SECTION_ICON[view]
  const title = settingsHeaderTitle(view)
  const sections = fullScreenTabs(profile)
  const highlighted = sidebarViewOf(view, profileModulesOf(profile))

  return (
    <header
      data-profile-settings-header
      className="flex min-h-11 shrink-0 items-center justify-between gap-2 border-b border-border/60 px-4"
    >
      {expanded ? (
        <div className="flex min-w-0 flex-1 items-center gap-2">
          <Button
            data-profile-settings-back
            size="xs"
            variant="ghost-muted"
            onClick={onClose}
            className="-ms-1.5 shrink-0"
          >
            <ArrowLeftIcon aria-hidden />
            <span className="narrow:sr-only">{t('Back to hub')}</span>
          </Button>
          <span aria-hidden className="h-4 w-px shrink-0 bg-border/60" />
          <nav
            aria-label={t('Profile settings')}
            data-profile-settings-tabs
            className="flex min-w-0 flex-1 items-center gap-0.5 overflow-x-auto py-1"
          >
            {sections.map(item => {
              const ItemIcon = item.icon
              const active = item.id === highlighted
              return (
                <Button
                  key={item.id}
                  size="xs"
                  variant={active ? 'ghost' : 'ghost-muted'}
                  data-profile-settings-tab={item.id}
                  aria-current={active ? 'page' : undefined}
                  data-pressed={active ? '' : undefined}
                  onClick={() => onSelect(item.id)}
                  className="shrink-0"
                >
                  <ItemIcon aria-hidden />
                  <span>{item.label}</span>
                </Button>
              )
            })}
          </nav>
        </div>
      ) : (
        <div className="flex min-w-0 flex-1 items-center">
          <DrawerSectionSwitcher
            icon={Icon}
            title={title}
            sections={sections}
            highlighted={highlighted}
            onSelect={onSelect}
          />
        </div>
      )}
      <div className="flex shrink-0 items-center gap-1">
        <IconButton
          label={expanded ? t('Dock as drawer') : t('Expand')}
          onClick={onToggleExpand}
        >
          {expanded ? <Minimize2Icon aria-hidden /> : <Maximize2Icon aria-hidden />}
        </IconButton>
        <IconButton label={t('Close')} onClick={onClose}>
          <XIcon aria-hidden />
        </IconButton>
      </div>
    </header>
  )
}

export function ProfileSettingsView({
  profile,
  view,
  expanded: controlledExpanded,
  onExpandedChange,
  onSelect,
  onClose,
  children,
}: {
  profile: ProfileDetail
  view: ProfileView
  /** Controlled full-screen mode (`false` = ~544 px Slide-Over Drawer, `true` = 100% full screen). */
  expanded?: boolean
  onExpandedChange?: (expanded: boolean) => void
  onSelect: (next: ProfileView) => void
  onClose: () => void
  children: ReactNode
}) {
  const rootRef = useRef<HTMLDivElement>(null)
  const scrollRef = useRef<HTMLDivElement>(null)
  const [innerExpanded, setInnerExpanded] = useState(false)
  const expanded = controlledExpanded ?? innerExpanded
  const [openedExpanded] = useState(expanded)

  const toggleExpand = () => {
    const next = !expanded
    if (controlledExpanded === undefined) setInnerExpanded(next)
    onExpandedChange?.(next)
  }

  useLayoutEffect(() => {
    if (scrollRef.current) scrollRef.current.scrollTop = 0
  }, [view])

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' || e.defaultPrevented || e.isComposing) return
      if (rootRef.current?.closest('[hidden]')) return
      if (e.target instanceof Element && e.target.closest('[data-terminal-drawer]')) return
      if (hasOpenNestedPopup()) return
      e.preventDefault()
      onClose()
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [onClose])

  const title = settingsHeaderTitle(view)

  return (
    <div
      ref={rootRef}
      data-profile-settings
      data-settings-mode={expanded ? 'full' : 'drawer'}
      data-profile-settings-section={view}
      className="absolute inset-0 z-sheet flex justify-end"
    >
      {!expanded ? (
        <div
          data-profile-settings-backdrop
          aria-hidden
          onClick={onClose}
          className="absolute inset-0 bg-background/64 animate-fade-in motion-reduce:animate-none"
        />
      ) : null}
      <aside
        role="dialog"
        aria-label={title}
        data-profile-settings-panel
        className={cn(
          'relative z-1 flex h-full flex-col bg-background motion-reduce:animate-none',
          openedExpanded ? 'animate-enter' : 'animate-drawer-in',
          expanded
            ? 'w-full'
            : 'w-[min(34rem,100%)] border-l border-border/60 shadow-popup',
        )}
      >
        <ProfileSettingsHeader
          profile={profile}
          view={view}
          expanded={expanded}
          onSelect={onSelect}
          onToggleExpand={toggleExpand}
          onClose={onClose}
        />
        <div
          ref={scrollRef}
          data-profile-settings-body
          className={cn(
            'min-h-0 flex-1 overflow-y-auto overscroll-contain [scrollbar-gutter:stable]',
            expanded ? 'px-8 py-6 narrow:px-4' : 'px-6 py-5',
          )}
        >
          <div
            key={view}
            data-profile-settings-content
            className={cn(
              'flex flex-col gap-8 animate-section-in motion-reduce:animate-none',
              expanded && (isWideProfileSettingsView(view) ? 'mx-auto w-full max-w-4xl' : 'mx-auto w-full max-w-3xl'),
            )}
          >
            {children}
          </div>
        </div>
      </aside>
    </div>
  )
}
