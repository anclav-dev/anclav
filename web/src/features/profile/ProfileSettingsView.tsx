/* Unified Profile Settings («Slide-Over Drawer (~544px) → Full Screen»):
   - Every section opened from `ControlHub` opens uniformly in the right-side
     Peek Slide-Over Drawer (`w-[min(34rem,100%)]`, subtle click-away scrim),
     its header a menu of the sections.
   - «⤢» (or `Configure` in `ProfileTopBar`) expands the panel to 100% width:
     the sections become a list on the left inside the panel
     (`ProfileSettingsNav`, as the Explorer's file tree), the content on the
     right under a header with only «⤡» and «✕» — the profile's name is in the
     top bar already. «⤡» collapses it back to the side; «✕», always last, and
     Esc close it (`HeaderControls`, `usePanelEscape`; docs/DESIGN.md §17).
   - Keeps one stable DOM tree across Expand ↔ Dock so `{children}` never
     unmount or lose local form state.
   - Synchronously resets scroll position on section switch before Spotlight. */
import { useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { CheckIcon, ChevronDownIcon } from 'lucide-react'

import type { ProfileDetail } from '~/shared/api'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { Button } from '~/shared/ui/button'
import { HeaderControls } from '~/shared/ui/header-controls'
import { Menu, MenuItem, MenuPopup, MenuTrigger } from '~/shared/ui/menu'
import { usePanelEscape } from '~/shared/ui/panel-escape'

import { isWideProfileSettingsView, sidebarViewOf, type ProfileView } from './profile-view'
import { ProfileSettingsNav } from './ProfileSettingsNav'
import { settingsSections, type SettingsSectionItem } from './settings-sections'
import { profileModulesOf, SECTION_ICON, SECTION_LABEL, type SectionIcon } from './sections'

function settingsHeaderTitle(view: ProfileView): string {
  if (view === 'browser') return t('Browser')
  if (view === 'device') return t('Device')
  if (view === 'modules') return t('Manage modules')
  return SECTION_LABEL[view]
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
  sections: readonly SettingsSectionItem[]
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
        <ChevronDownIcon
          aria-hidden
          className="size-3.5 shrink-0 text-muted-foreground transition-transform duration-hover ease-out in-data-popup-open:rotate-180 motion-reduce:transition-none"
        />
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
  view,
  expanded,
  sections,
  highlighted,
  onSelect,
  onToggleExpand,
  onClose,
}: {
  view: ProfileView
  expanded: boolean
  sections: readonly SettingsSectionItem[]
  highlighted: ProfileView | null
  onSelect: (next: ProfileView) => void
  onToggleExpand: () => void
  onClose: () => void
}) {
  return (
    <header
      data-profile-settings-header
      className={cn(
        'flex shrink-0 items-center justify-between gap-2 border-b border-border/60',
        expanded ? 'h-9 px-2' : 'min-h-11 px-4',
      )}
    >
      {expanded ? <span aria-hidden className="flex-1" /> : (
        <div className="flex min-w-0 flex-1 items-center">
          <DrawerSectionSwitcher
            icon={SECTION_ICON[view]}
            title={settingsHeaderTitle(view)}
            sections={sections}
            highlighted={highlighted}
            onSelect={onSelect}
          />
        </div>
      )}
      <HeaderControls expand={{ expanded, onToggle: onToggleExpand }} onClose={onClose} />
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

  usePanelEscape(rootRef, onClose)

  const title = settingsHeaderTitle(view)
  const sections = settingsSections(profile)
  const highlighted = sidebarViewOf(view, profileModulesOf(profile))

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
          'relative z-1 flex h-full bg-background transition-[width] duration-surface ease-drawer motion-reduce:animate-none motion-reduce:transition-none',
          openedExpanded ? 'animate-enter' : 'animate-drawer-in',
          expanded
            ? 'w-full'
            : 'w-[min(34rem,100%)] border-l border-border/60 shadow-popup',
        )}
      >
        {expanded ? <ProfileSettingsNav sections={sections} selected={highlighted} onSelect={onSelect} /> : null}
        <div data-profile-settings-main className="flex min-w-0 flex-1 flex-col">
          <ProfileSettingsHeader
            view={view}
            expanded={expanded}
            sections={sections}
            highlighted={highlighted}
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
        </div>
      </aside>
    </div>
  )
}
