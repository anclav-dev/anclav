/* The «Hide / Show sidebar» button, as in Claude: the panel icon to the left
   of the logo; collapsed — the same icon at the start of the page's top line.
   Holding ⌘ reveals the shortcut badge via `<ShortcutHint />`. */
import { PanelLeftIcon } from 'lucide-react'

import { Button, type ButtonSize } from '~/shared/ui/button'
import { Dot } from '~/shared/ui/dot'
import { ShortcutHint } from '~/shared/ui/shortcut-hint'
import { Tooltip, TooltipPopup, TooltipTrigger } from '~/shared/ui/tooltip'
import { t } from '~/shared/i18n'
import { ActionKeys } from '~/shared/ui/hint'

export function SidebarToggle({
  collapsed,
  size = 'icon-sm',
  attentionCount = 0,
  onToggle,
}: {
  collapsed: boolean
  size?: ButtonSize
  attentionCount?: number
  onToggle: () => void
}) {
  const showAttention = collapsed && attentionCount > 0
  const baseLabel = collapsed ? t('Show the sidebar') : t('Hide the sidebar')
  const label = showAttention ? `${baseLabel} · ${t('Session transfer')} (${attentionCount})` : baseLabel
  return (
    <Tooltip>
      <TooltipTrigger render={
        <Button variant="ghost-muted" size={size} aria-label={label} aria-expanded={!collapsed}
          onClick={e => { e.stopPropagation(); onToggle() }} />
      }>
        <PanelLeftIcon aria-hidden />
        {showAttention ? (
          <Dot tone="attention" aria-hidden data-sidebar-attention className="absolute top-1 right-1" />
        ) : null}
        <ShortcutHint action="sidebar.toggle" placement="overlay-bottom-start" />
      </TooltipTrigger>
      <TooltipPopup side="bottom" shortcut={<ActionKeys action="sidebar.toggle" />}
        hint={showAttention ? t('Logins from your own browser wait to be imported') : undefined}>
        {label}
      </TooltipPopup>
    </Tooltip>
  )
}
