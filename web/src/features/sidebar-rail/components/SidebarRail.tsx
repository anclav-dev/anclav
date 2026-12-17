/* The sidebar folded to a rail of icons (56 px): on top — unfold it, the
   wordmark; then the sections, a line, the list of things (it needs the
   whole panel, so its icon unfolds it); at the bottom — the account menu.
   Every icon names itself in a tooltip and for the screen reader. */
import type { ReactNode } from 'react'
import { PanelLeftOpenIcon } from 'lucide-react'

import { t } from '~/shared/i18n'
import { SidebarMenuButton } from '~/shared/ui/sidebar'
import { Tooltip, TooltipPopup, TooltipTrigger } from '~/shared/ui/tooltip'
import { ActionKeys } from '~/shared/ui/hint'

export type RailItem = {
  /** The element id (the sections keep `tab-<id>`, the pages are labelled by it). */
  id?: string
  label: string
  icon: ReactNode
  active?: boolean
  /** A grey line under the name: what it does, when the name does not say it. */
  hint?: string
  /** The keys that do the same (`KEY_ACTIONS`). */
  action?: string
  onClick: () => void
}

function RailButton({ item }: { item: RailItem }) {
  return (
    <Tooltip>
      <TooltipTrigger render={
        <SidebarMenuButton size="icon" id={item.id} isActive={item.active} aria-label={item.label}
          aria-current={item.active ? 'page' : undefined} onClick={item.onClick} />
      }>
        {item.icon}
      </TooltipTrigger>
      <TooltipPopup side="right" hint={item.hint} shortcut={item.action ? <ActionKeys action={item.action} /> : undefined}>
        {item.label}
      </TooltipPopup>
    </Tooltip>
  )
}

export function SidebarRail({ home, items, list, update, search, transfer, account, onUnfold }: {
  /** The wordmark button (home). */
  home: ReactNode
  items: RailItem[]
  /** The panel's profiles list: its icon unfolds the panel where the list lives. */
  list: { label: string; icon: ReactNode }
  /** Optional app update indicator sitting above quick search. */
  update?: ReactNode
  /** Quick search / switcher icon sitting directly above the account menu. */
  search?: RailItem
  /** Optional incoming session-transfer icon sitting right above Settings. */
  transfer?: RailItem
  /** The account menu with its own compact trigger. */
  account: ReactNode
  onUnfold: () => void
}) {
  return (
    <nav aria-label={t('Sidebar')} data-sidebar-rail data-tauri-drag-region
      className="sticky top-0 flex h-full w-14 flex-col items-center gap-1.5 py-3">
      <RailButton item={{ label: t('Expand the sidebar'), icon: <PanelLeftOpenIcon aria-hidden />, action: 'sidebar.toggle', onClick: onUnfold }} />
      <div className="flex h-10 items-center">{home}</div>
      {items.map(item => <RailButton key={item.id || item.label} item={item} />)}
      <span aria-hidden className="my-1.5 h-px w-6 bg-border" />
      <RailButton item={{ label: list.label, icon: list.icon, hint: t('Expand the sidebar to see your profiles'), onClick: onUnfold }} />
      <div className="mt-auto flex flex-col items-center gap-1.5">
        {update}
        {search ? <RailButton item={search} /> : null}
        {transfer ? <RailButton item={transfer} /> : null}
        {account}
      </div>
    </nav>
  )
}
