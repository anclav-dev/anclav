/* The process monitor's card, the same on the profile's page and in its own
   window: the views CPU · Memory · Disk · Network as tabs in its head, how
   many processes, the search, the view menu («Columns», `process-menu.ts`)
   and, on the page, «Open in a window»; then the list of the view's columns
   (`ProcessList`), and what the view cannot count said under it. A view this
   machine cannot give (an older one) is offered disabled with its reason. The
   person's layout is kept per view (`process-layout.ts`). */
import { useState } from 'react'
import { AppWindowIcon, Columns3CogIcon, CpuIcon, HardDriveIcon, InfoIcon, MemoryStickIcon, NetworkIcon } from 'lucide-react'

import { errorMessage, type ProcessReads, type ProcessRow, type ProcessSample } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { IconButton } from '~/shared/ui/button'
import { Menu, MenuCheckboxItem, MenuItem, MenuPopup, MenuSeparator, MenuTrigger } from '~/shared/ui/menu'
import { Panel } from '~/shared/ui/panel'
import { SearchInput } from '~/shared/ui/input-group'
import { TableRowsSkeleton } from '~/shared/ui/skeleton'
import { Tabs, TabsList, TabsTab } from '~/shared/ui/tabs'
import { VisibleText } from '~/shared/ui/visible-text'

import { PROCESS_TABS, columnAvailable, tabAvailable, tabLabel, type ProcessTab } from './process-columns'
import {
  defaultLayout, moveColumn, nextSort, resizeColumn, shownColumns, sortedRows, toggleColumn, type Layouts,
} from './process-layout'
import { moveEntries, viewMenuEntries, type ViewMenu } from './process-menu'
import type { LayoutChange } from './useProcessLayouts'
import { searched } from './process-table'
import { ProcessList } from './ProcessList'

const SKELETON_ROWS = 8
const TAB_ICONS = { cpu: CpuIcon, memory: MemoryStickIcon, disk: HardDriveIcon, network: NetworkIcon }

export function ProcessMonitor({ tab, onTab, layouts, change, sample, error, direct, charts, onOpenWindow, onEnd, onKill }: {
  tab: ProcessTab
  onTab: (tab: ProcessTab) => void
  /** The person's layouts (`useProcessLayouts`) and how to change one. */
  layouts: Layouts
  change: LayoutChange
  sample: ProcessSample | null
  error: unknown
  /** A Direct VPS: other users' processes may not be looked into. */
  direct: boolean
  /** The charts above, where there are any: shown now and how to turn them. */
  charts?: { shown: boolean; onToggle: () => void }
  /** On the profile's page: opens the monitor in its own window. */
  onOpenWindow?: () => void
  onEnd: (row: ProcessRow) => void
  onKill: (row: ProcessRow) => void
}) {
  const [query, setQuery] = useState('')
  const reads: ProcessReads | null = sample?.reads ?? null
  // A view this machine cannot give (one kept from a newer machine) shows CPU.
  const view = tabAvailable(tab, reads) ? tab : 'cpu'
  const layout = layouts[view]
  const set = (next: typeof layout, done = true) => change(view, next, done)
  const available = (key: Parameters<typeof columnAvailable>[0]) => columnAvailable(key, reads)
  const columns = shownColumns(layout, available)
  const menu: ViewMenu = {
    layout, available, charts,
    onToggle: key => set(toggleColumn(layout, key)),
    onReset: () => set(defaultLayout(view)),
  }
  const rows = sample ? sortedRows(searched(sample.processes, query), layout.sort) : null
  const total = sample?.processes.length ?? 0
  return (
    <Panel flush>
      <Tabs value={view} onValueChange={next => onTab(next)} look="header">
        <div className="flex min-w-0 items-center gap-2 border-b border-border/60 ps-2 pe-3">
          <TabsList aria-label={t('Process views')} className="min-w-0 flex-1">
            {PROCESS_TABS.map(view => <ViewTab key={view} view={view} reads={reads} />)}
          </TabsList>
          {sample ? <span className="shrink-0 text-xs text-muted-foreground tabular-nums">{countWords(rows?.length ?? 0, total, query)}</span> : null}
          <SearchInput size="sm" className="w-48 shrink-0" value={query} placeholder={t('Search processes')}
            aria-label={t('Search processes')} onChange={e => setQuery(e.target.value)} />
          <ViewMenuButton menu={menu} />
          {onOpenWindow
            ? (
              <IconButton label={t('Open in a window')} hint={t('The same list in a window of its own')} onClick={onOpenWindow}>
                <AppWindowIcon aria-hidden />
              </IconButton>
            )
            : null}
        </div>
      </Tabs>
      {error ? (
        <div className="flex min-h-11 items-center gap-2 px-4 text-xs text-muted-foreground">
          <VisibleText text={errorMessage(error)} />
        </div>
      ) : !rows ? (
        <TableRowsSkeleton rows={SKELETON_ROWS} columns={5} header label={t('Loading processes')} />
      ) : rows.length === 0 ? (
        <div className="flex min-h-11 items-center px-4 text-xs text-muted-foreground">
          <VisibleText text={t('No process matches «{q}»', { q: query.trim() })} />
        </div>
      ) : (
        <ProcessList rows={rows} columns={columns} layout={layout} onEnd={onEnd} onKill={onKill}
          onSort={key => set({ ...layout, sort: nextSort(layout.sort, key) })}
          onMove={(key, before) => set(moveColumn(layout, key, before))}
          onResize={(key, px, done) => set(resizeColumn(layout, key, px), done)}
          menu={at => {
            const moves = at ? moveEntries(columns, at, (key, before) => set(moveColumn(layout, key, before))) : []
            return [...viewMenuEntries(menu), ...(moves.length ? ['sep' as const, ...moves] : [])]
          }} />
      )}
      <ViewNote tab={view} reads={reads} direct={direct} />
    </Panel>
  )
}

function ViewTab({ view, reads }: { view: ProcessTab; reads: ProcessReads | null }) {
  const Icon = TAB_ICONS[view]
  const on = tabAvailable(view, reads)
  return (
    <TabsTab value={view} disabled={!on}>
      <Icon aria-hidden className="size-3.5" />
      {tabLabel(view)}
    </TabsTab>
  )
}

/** What a view cannot count, under its list: said once, never a made-up zero. */
function ViewNote({ tab, reads, direct }: { tab: ProcessTab; reads: ProcessReads | null; direct: boolean }) {
  const older = reads !== null && !reads.times
  const text = older
    ? t('This machine runs an earlier version and tells only part of this: columns without numbers are hidden, disk and network are unavailable.')
    : tab === 'network' && reads?.networkUnsupported
      ? t("The server's kernel is too old to count network use per process.")
      : tab === 'network'
      ? t('Counted: TCP connections open now and those closed while this list is open. UDP (DNS lookups, for one) is not counted.')
      : direct && tab !== 'cpu'
        ? t("The server lets no one look into another user's processes: theirs show a dash.")
        : null
  if (!text) return null
  return (
    <div className="flex min-h-9 items-center gap-2 border-t border-border/60 px-4 py-2 text-xs text-muted-foreground">
      <InfoIcon aria-hidden className="size-3.5 shrink-0" />
      {text}
    </div>
  )
}

function ViewMenuButton({ menu }: { menu: ViewMenu }) {
  const entries = viewMenuEntries(menu)
  return (
    <Menu>
      <MenuTrigger render={<IconButton label={t('Columns')} hint={t('Show, hide or reset the columns of this view')} />}>
        <Columns3CogIcon aria-hidden />
      </MenuTrigger>
      <MenuPopup align="end" className="min-w-56">
        {entries.map((e, i) => {
          if (e === 'sep') return <MenuSeparator key={`s${i}`} />
          if ('items' in e) return null
          return e.checked === undefined
            ? <MenuItem key={e.label} hint={e.hint} onClick={e.run}>{e.label}</MenuItem>
            : (
              <MenuCheckboxItem key={e.label} checked={e.checked} disabled={e.disabled} closeOnClick={false}
                onCheckedChange={() => e.run()}>
                {e.label}
              </MenuCheckboxItem>
            )
        })}
      </MenuPopup>
    </Menu>
  )
}

function countWords(shown: number, total: number, query: string): string {
  return query.trim() && shown !== total
    ? t('{shown} of {total}', { shown, total })
    : tn(total, { one: '{n} process', other: '{n} processes' })
}
