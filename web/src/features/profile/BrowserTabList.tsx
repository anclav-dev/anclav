/* The browser's open tabs under the profile's «Browser» block (ADR 0009):
   each with the icon the browser shows for it (a plain window when the page
   has none), its title, where it is, and whether it is the one shown or
   asleep. At most five, the rest behind «N more tabs» that unfolds them in
   place (the shared `MoreList`). Asked again only when the profile's row
   says they changed (`browserTabs`); nothing on a timer. A list that could
   not be read shows nothing: it only shows, nothing waits on it. */
import { useEffect, useState } from 'react'
import { AppWindowIcon } from 'lucide-react'

import { api, type BrowserTab, type BrowserTabs } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { MoreList } from '~/shared/ui/more-list'
import { RowsSkeleton } from '~/shared/ui/skeleton'
import { VisibleText } from '~/shared/ui/visible-text'

import { tabIcon, tabMark, tabPlace, tabTitle } from './browser-block'

/** Rows the skeleton shows while the first list comes. */
const SKELETON_ROWS = 2

/** The profile's tabs for `revision` (0: none to ask for). A newer revision
 *  keeps the list on screen until the new one comes; `failed`: the first ask
 *  failed and nothing is shown. The block shows the list only while the
 *  browser runs, so a closed browser's list never comes back with the next. */
function useBrowserTabs(id: string, revision: number): { tabs: BrowserTabs | null; failed: boolean } {
  const [kept, setKept] = useState<{ id: string; tabs: BrowserTabs | null; failed: boolean } | null>(null)
  useEffect(() => {
    if (revision <= 0) return
    let current = true
    api.browserTabs(id).then(
      tabs => { if (current) setKept({ id, tabs, failed: false }) },
      () => { if (current) setKept(k => (k?.id === id && k.tabs ? k : { id, tabs: null, failed: true })) },
    )
    return () => { current = false }
  }, [id, revision])
  const mine = revision > 0 && kept?.id === id ? kept : null
  return { tabs: mine?.tabs ?? null, failed: mine?.failed ?? false }
}

function TabRow({ tab }: { tab: BrowserTab }) {
  const icon = tabIcon(tab)
  const mark = tabMark(tab)
  return (
    <div data-browser-tab className="flex h-10 items-center gap-2.5 border-t border-border/60 px-4 text-sm first:border-t-0">
      {icon ? (
        <img src={icon} alt="" draggable={false} className={cn('size-4 shrink-0 rounded-xs', tab.sleeping && 'opacity-50')} />
      ) : (
        <AppWindowIcon aria-hidden className={cn('size-4 shrink-0 text-muted-foreground', tab.sleeping && 'opacity-50')} />
      )}
      <span className={cn('flex min-w-0 flex-1 items-baseline gap-2', tab.sleeping && 'text-muted-foreground')}>
        <span className="truncate"><VisibleText text={tabTitle(tab)} /></span>
        <span className="shrink-0 text-xs text-muted-foreground"><VisibleText text={tabPlace(tab.url)} /></span>
      </span>
      {mark ? <span className="shrink-0 text-xs text-muted-foreground">{mark}</span> : null}
    </div>
  )
}

export function BrowserTabList({ id, revision }: { id: string; revision: number }) {
  const { tabs, failed } = useBrowserTabs(id, revision)
  if (revision <= 0 || failed) return null
  if (!tabs) {
    return (
      <div className="border-t border-border/60 px-2">
        <RowsSkeleton rows={SKELETON_ROWS} size="tab" label={t('Loading tabs')} />
      </div>
    )
  }
  if (tabs.tabs.length === 0) return null
  const beyond = Math.max(0, tabs.total - tabs.tabs.length)
  const rows = tabs.tabs.map((tab, i) => <TabRow key={i} tab={tab} />)
  return (
    <div data-browser-tabs role="group" aria-label={t('Open tabs')} className="border-t border-border/60">
      <MoreList items={rows} more={n => tn(n + beyond, { one: '{n} more tab', other: '{n} more tabs' })} />
    </div>
  )
}
