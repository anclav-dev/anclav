/* Pending computer-tool request banner at the top of the menu bar popover:
   keeps live via `api.toolAsks()` + `api.onToolAsks(...)` and jumps straight
   to the main window's ask dialog on click. */
import { useEffect, useState } from 'react'
import { ArrowUpRightIcon, BellIcon } from 'lucide-react'

import { api, type ToolAsk } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import { VisibleText } from '~/shared/ui/visible-text'

function useTrayToolAsks(): ToolAsk[] {
  const [asks, setAsks] = useState<ToolAsk[]>([])
  useEffect(() => {
    let live = true
    let pushed = false
    const stop = api.onToolAsks(next => {
      if (!live) return
      pushed = true
      setAsks(next)
    })
    api.toolAsks().then(next => {
      if (live && !pushed) setAsks(next)
    }, () => {
      // The next change brings them.
    })
    return () => {
      live = false
      stop()
    }
  }, [])
  return asks
}

export function TrayToolAsksBanner() {
  const asks = useTrayToolAsks()
  const first = asks[0]
  if (!first) return null
  const extra = asks.length - 1
  return (
    <div className="px-1 pt-0.5 pb-1">
      <Button
        data-tray-tool-asks={asks.length}
        variant="warning-outline"
        size="compact"
        className="w-full justify-between gap-2 text-left"
        onClick={() => { void api.trayOpenMain() }}
      >
        <span className="flex min-w-0 items-center gap-1.5">
          <BellIcon aria-hidden className="size-3.5 shrink-0" />
          <span className="truncate">
            <VisibleText text={t('Tool request: {tool}', { tool: first.toolName })} />
          </span>
          {extra > 0 ? (
            <span className="shrink-0 rounded-xs bg-warning/16 px-1 text-3xs leading-4 tabular-nums">
              +{extra}
            </span>
          ) : null}
        </span>
        <span className="flex shrink-0 items-center gap-1 text-2xs">
          <span>{t('Open')}</span>
          <ArrowUpRightIcon aria-hidden className="size-3 shrink-0" />
        </span>
      </Button>
    </div>
  )
}
