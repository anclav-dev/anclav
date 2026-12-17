/* Geist menu for choosing profile grouping (`Folders`, `Status`, `Location`,
   `None`) and sorting (`Name`, `Recent`, `Status`, `Disk`), shared between
   the Sidebar header and the Home Machines card. */
import { ArrowUpDownIcon, ListFilterIcon } from 'lucide-react'

import { t } from '~/shared/i18n'
import {
  PROFILE_GROUP_BY,
  PROFILE_SORT_BY,
  groupByLabel,
  isProfileGroupBy,
  isProfileSortBy,
  sortByLabel,
  type ProfileGroupBy,
  type ProfileSortBy,
} from '~/shared/profile-org'
import { Button } from '~/shared/ui/button'
import {
  Menu,
  MenuGroup,
  MenuGroupLabel,
  MenuPopup,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuTrigger,
} from '~/shared/ui/menu'
import { SidebarHeaderIconButton } from '~/shared/ui/sidebar'
import { withHint } from '~/shared/ui/hint'

export function ProfileOrgMenu({
  groupBy,
  sortBy,
  onGroupBy,
  onSortBy,
  triggerLook = 'sidebar',
}: {
  groupBy: ProfileGroupBy
  sortBy: ProfileSortBy
  onGroupBy: (next: ProfileGroupBy) => void
  onSortBy: (next: ProfileSortBy) => void
  /** `sidebar`: bare icon button for the Sidebar header; `toolbar`: labelled xs button for Home. */
  triggerLook?: 'sidebar' | 'toolbar'
}) {
  const trigger = triggerLook === 'sidebar' ? (
    <SidebarHeaderIconButton label={t('Group & sort')} data-keep-menu="">
      <ListFilterIcon />
    </SidebarHeaderIconButton>
  ) : (
    <Button size="xs" variant="ghost-muted" aria-label={t('Group & sort')}>
      <ArrowUpDownIcon aria-hidden />
      <span>{sortByLabel(sortBy)}</span>
    </Button>
  )

  return (
    <Menu>
      {triggerLook === 'sidebar' ? <MenuTrigger render={trigger} />
        : withHint(<MenuTrigger render={trigger} />, t('Choose how profiles are grouped and ordered'))}
      <MenuPopup align="end">
        <MenuGroup>
          <MenuGroupLabel>{t('Group by')}</MenuGroupLabel>
          <MenuRadioGroup value={groupBy} onValueChange={v => { if (isProfileGroupBy(v)) onGroupBy(v) }}>
            {PROFILE_GROUP_BY.map(option => (
              <MenuRadioItem key={option} value={option} hint={groupByHint(option)}>{groupByLabel(option)}</MenuRadioItem>
            ))}
          </MenuRadioGroup>
        </MenuGroup>
        <MenuSeparator />
        <MenuGroup>
          <MenuGroupLabel>{t('Sort by')}</MenuGroupLabel>
          <MenuRadioGroup value={sortBy} onValueChange={v => { if (isProfileSortBy(v)) onSortBy(v) }}>
            {PROFILE_SORT_BY.map(option => (
              <MenuRadioItem key={option} value={option} hint={sortByHint(option)}>{sortByLabel(option)}</MenuRadioItem>
            ))}
          </MenuRadioGroup>
        </MenuGroup>
      </MenuPopup>
    </Menu>
  )
}

function groupByHint(groupBy: ProfileGroupBy): string {
  switch (groupBy) {
    case 'folders': return t('Under your folders')
    case 'status': return t('Running apart from stopped')
    case 'location': return t('This computer apart from each server')
    case 'none': return t('One list, no groups')
  }
}

/** Pinned profiles stay first whatever the order. */
function sortByHint(sortBy: ProfileSortBy): string {
  switch (sortBy) {
    case 'name': return t('A to Z')
    case 'recent': return t('Last used first')
    case 'status': return t('Running first')
    case 'disk': return t('Biggest disk first')
  }
}
