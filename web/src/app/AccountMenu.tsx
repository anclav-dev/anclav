/* The bottom of the sidebar: in production there is a single destination
   (Settings), rendered as a direct sidebar row so one click opens it.
   In development builds that include the component gallery, it opens a menu
   above the trigger instead. */
import { ChevronsUpDownIcon, SettingsIcon } from 'lucide-react'

import { t } from '~/shared/i18n'
import { Menu, MenuItem, MenuPopup, MenuTrigger } from '~/shared/ui/menu'
import { ShortcutHint } from '~/shared/ui/shortcut-hint'
import { SidebarMenuButton } from '~/shared/ui/sidebar'
import { Tooltip, TooltipPopup, TooltipTrigger } from '~/shared/ui/tooltip'

import type { Tab, TabItem } from './tabs'
import { ActionKeys, Hint } from '~/shared/ui/hint'

export function AccountMenu({ items, selectedTab, onPick, compact = false }: {
  items: TabItem[]
  selectedTab: Tab | null
  onPick: (t: TabItem) => void
  /** In the folded sidebar rail: icon-only button with tooltip and screen-reader label. */
  compact?: boolean
}) {
  if (items.length === 0) return null

  const active = items.some(item => item.id === selectedTab)
  if (items.length === 1) {
    const item = items[0]
    if (compact) {
      return (
        <span className="relative inline-flex">
          <Tooltip>
            <TooltipTrigger render={
              <SidebarMenuButton
                size="icon"
                id={`tab-${item.id}`}
                data-account-menu
                aria-label={item.label}
                aria-current={active ? 'page' : undefined}
                isActive={active}
                onClick={() => onPick(item)}
              />
            }>
              <item.icon aria-hidden />
            </TooltipTrigger>
            <TooltipPopup side="right" hint={item.hint} shortcut={item.action ? <ActionKeys action={item.action} /> : undefined}>
              {item.label}
            </TooltipPopup>
          </Tooltip>
          {item.id === 'settings' ? <ShortcutHint action="settings.open" placement="overlay-top-right" /> : null}
        </span>
      )
    }
    return (
      <Hint side="right" text={item.hint}>
      <SidebarMenuButton
        id={`tab-${item.id}`}
        data-account-menu
        isActive={active}
        aria-current={active ? 'page' : undefined}
        className="relative"
        onClick={() => onPick(item)}
      >
        <item.icon aria-hidden />
        <span className="min-w-0 flex-1 truncate">{item.label}</span>
        {item.id === 'settings' ? <ShortcutHint action="settings.open" placement="overlay-right" /> : null}
      </SidebarMenuButton>
      </Hint>
    )
  }

  const hasSettings = items.some(item => item.id === 'settings')
  return (
    <Menu>
      {compact ? (
        <span className="relative inline-flex">
          <MenuTrigger render={
            <SidebarMenuButton size="icon" data-account-menu aria-label={t('Settings')} isActive={active} />
          }>
            <SettingsIcon aria-hidden />
          </MenuTrigger>
          {hasSettings ? <ShortcutHint action="settings.open" placement="overlay-top-right" /> : null}
        </span>
      ) : (
        <MenuTrigger render={
          <SidebarMenuButton data-account-menu isActive={active}
            className="relative data-popup-open:bg-sidebar-row-hover" />
        }>
          <SettingsIcon aria-hidden />
          <span className="min-w-0 flex-1 truncate">{t('Settings')}</span>
          <ChevronsUpDownIcon aria-hidden className="size-4 shrink-0 text-muted-foreground" />
          {hasSettings ? <ShortcutHint action="settings.open" placement="overlay-right" /> : null}
        </MenuTrigger>
      )}
      <MenuPopup side={compact ? 'right' : 'top'} align={compact ? 'end' : 'start'} sideOffset={6}
        className={compact ? 'min-w-60' : 'w-(--anchor-width) min-w-60'}>
        {items.map(item => (
          <MenuItem key={item.id} id={`tab-${item.id}`} onClick={() => onPick(item)}>
            <item.icon aria-hidden />
            {item.label}
          </MenuItem>
        ))}
      </MenuPopup>
    </Menu>
  )
}
