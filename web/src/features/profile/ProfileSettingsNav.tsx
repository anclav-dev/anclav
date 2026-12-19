/* The expanded profile settings' list of sections (the person's «D1»): a column
   on the left inside the panel, as the Explorer's file tree and the app's own
   Settings — per row the section's own icon (the one it has elsewhere in the
   app, plain, 14 px as the tree's) and its name, the chosen one marked,
   nothing on the right of a row. ↑/↓ (and Home/End) move along the rows, Enter or Space
   opens one. Which sections a profile has: `settingsSections`
   (`settings-sections.ts`). */
import type { KeyboardEvent } from 'react'

import { t } from '~/shared/i18n'
import { SidebarMenuButton } from '~/shared/ui/sidebar'

import type { ProfileView } from './profile-view'
import type { SettingsSectionItem } from './settings-sections'

const ROW = '[data-profile-settings-nav-item]'

/** ↑/↓/Home/End move the focus along the rows (wrapping around). */
function moveFocus(e: KeyboardEvent<HTMLElement>) {
  const rows = [...e.currentTarget.querySelectorAll<HTMLElement>(ROW)]
  const at = rows.findIndex(row => row === document.activeElement)
  const next = e.key === 'ArrowDown' ? (at + 1) % rows.length
    : e.key === 'ArrowUp' ? (at <= 0 ? rows.length - 1 : at - 1)
      : e.key === 'Home' ? 0
        : e.key === 'End' ? rows.length - 1
          : null
  if (next === null || rows.length === 0) return
  e.preventDefault()
  rows[next]?.focus()
}

export function ProfileSettingsNav({ sections, selected, onSelect }: {
  sections: readonly SettingsSectionItem[]
  selected: ProfileView | null
  onSelect: (next: ProfileView) => void
}) {
  return (
    <nav
      aria-label={t('Profile settings')}
      data-profile-settings-nav
      onKeyDown={moveFocus}
      className="flex w-56 shrink-0 flex-col gap-0.5 overflow-y-auto border-r border-border/60 bg-background p-2 animate-section-in motion-reduce:animate-none narrow:w-44"
    >
      {sections.map(item => {
        const Icon = item.icon
        const on = item.id === selected
        return (
          <SidebarMenuButton
            key={item.id}
            data-profile-settings-nav-item={item.id}
            aria-current={on ? 'page' : undefined}
            isActive={on}
            onClick={() => onSelect(item.id)}
          >
            <Icon aria-hidden className="size-3.5" />
            <span>{item.label}</span>
          </SidebarMenuButton>
        )
      })}
    </nav>
  )
}
