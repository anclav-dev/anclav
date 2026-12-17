/* The machine's processes as one card of aligned columns, the view's own
   (`process-columns.ts`) in the person's order and widths: the name (its
   arguments quieter after it) first, numbers at the right in tabular
   figures, a dash where the machine read no number. The heading row sorts,
   moves and resizes them (`ProcessHeader`). The system's processes read
   quieter; the ones that keep the machine running carry a lock and no way to
   end them. «End process» shows on the row under the pointer (and in its
   right-click menu); rows keep their places while the pointer is over the
   list, so the one aimed at does not move away. A list wider than its card
   scrolls sideways. */
import { useRef, useState } from 'react'
import { LockIcon, OctagonXIcon } from 'lucide-react'

import type { ProcessRow } from '~/shared/api'
import { cn } from '~/shared/lib/cn'
import type { MenuEntry } from '~/shared/lib/context-menu'
import { t } from '~/shared/i18n'
import { IconButton } from '~/shared/ui/button'
import { useContextItems } from '~/shared/ui/context-menu'
import { FullText, Hint } from '~/shared/ui/hint'
import { NearView } from '~/shared/ui/near-view'
import { VisibleText } from '~/shared/ui/visible-text'

import { COLUMNS, type ColumnKey } from './process-columns'
import { ProcessHeader } from './ProcessHeader'
import { gridOf, minWidthOf, widthOf, type TabLayout } from './process-layout'
import { keepOrder } from './process-table'

/** Rows mounted together: a long list keeps only a screenful or two. */
const CHUNK = 40
const ROW_PX = 28
/** Numbers that read as nothing happening are quieter. */
const QUIET_KEYS: ReadonlySet<ColumnKey> = new Set(['pid', 'user', 'up', 'cpuTime'])

export function ProcessList({ rows, columns, layout, onSort, onMove, onResize, menu, onEnd, onKill }: {
  /** Searched and sorted. */
  rows: ProcessRow[]
  /** The columns shown, in order. */
  columns: ColumnKey[]
  layout: TabLayout
  onSort: (key: ColumnKey) => void
  onMove: (key: ColumnKey, before: ColumnKey | null) => void
  onResize: (key: ColumnKey, px: number | null, done: boolean) => void
  menu: (at: ColumnKey | null) => MenuEntry[]
  onEnd: (row: ProcessRow) => void
  onKill: (row: ProcessRow) => void
}) {
  const [held, setHeld] = useState<number[] | null>(null)
  const list = useRef<HTMLDivElement>(null)
  const shown = keepOrder(rows, held)
  useContextItems(list, e => {
    const pid = Number((e.target as Element | null)?.closest<HTMLElement>('[data-pid]')?.dataset.pid)
    const row = shown.find(r => r.pid === pid)
    if (!row || row.kind === 'protected') return null
    return [
      { label: t('End process'), run: () => onEnd(row), hint: t('Ask it to close; it can save its work first') },
      { label: t('End at once'), danger: true, run: () => onKill(row), hint: t('Stop it right now; unsaved work is lost') },
    ]
  })
  const grid = gridOf(columns, layout)
  const chunks: ProcessRow[][] = []
  for (let i = 0; i < shown.length; i += CHUNK) chunks.push(shown.slice(i, i + CHUNK))
  return (
    <div role="table" aria-label={t('Processes')} className="flex min-w-0 flex-col overflow-x-auto">
      <div className="flex w-full flex-col" style={{ minWidth: minWidthOf(columns, layout) }}>
        <ProcessHeader columns={columns} grid={grid} sort={layout.sort} widthOf={key => widthOf(layout, key)} onSort={onSort} onMove={onMove}
          onResize={onResize} menu={menu} />
        <div ref={list} role="rowgroup" className="flex flex-col py-1"
          onMouseEnter={() => setHeld(rows.map(r => r.pid))} onMouseLeave={() => setHeld(null)}>
          {chunks.map((chunk, i) => (
            <NearView key={i} estimate={chunk.length * ROW_PX}>
              {chunk.map(r => <Row key={`${r.pid}:${r.started}`} row={r} columns={columns} grid={grid} onEnd={onEnd} />)}
            </NearView>
          ))}
        </div>
      </div>
    </div>
  )
}

function Row({ row: r, columns, grid, onEnd }: {
  row: ProcessRow
  columns: ColumnKey[]
  grid: string
  onEnd: (row: ProcessRow) => void
}) {
  return (
    <div role="row" data-pid={r.pid} style={{ gridTemplateColumns: grid }}
      className="group/row grid h-7 items-center gap-x-3 px-4 text-xs tabular-nums transition-colors duration-hover any-hover:hover:bg-accent/60">
      {columns.map(key => (key === 'name' ? <NameCell key={key} row={r} /> : <NumberCell key={key} row={r} column={key} />))}
      <span role="cell" className="flex justify-end">
        {r.kind === 'protected' ? null : (
          <span className="opacity-0 transition-opacity duration-hover group-hover/row:opacity-100 group-focus-within/row:opacity-100">
            <IconButton size="icon-micro" label={t('End process')} hint={t('Ask it to close; it can save its work first')} onClick={() => onEnd(r)}>
              <OctagonXIcon aria-hidden />
            </IconButton>
          </span>
        )}
      </span>
    </div>
  )
}

function NameCell({ row: r }: { row: ProcessRow }) {
  const quiet = r.kind !== 'user'
  return (
    <span role="cell" className="flex min-w-0 items-center gap-1.5">
      <span className={cn('truncate', quiet ? 'text-muted-foreground' : 'font-medium text-foreground')}>
        <VisibleText text={r.name} />
      </span>
      {r.kind === 'protected'
        ? (
          <Hint text={t('The machine needs it to run, so it can\'t be ended')}>
            <LockIcon role="img" aria-label={t('Keeps the machine running')} className="size-3 shrink-0 text-muted-foreground" />
          </Hint>
        )
        : null}
      {r.args ? <FullText text={r.args} className="flex-1 font-mono text-muted-foreground/70" /> : null}
    </span>
  )
}

function NumberCell({ row, column }: { row: ProcessRow; column: ColumnKey }) {
  const c = COLUMNS[column]
  const value = c.value(row)
  const quiet = QUIET_KEYS.has(column) || value === null || value === 0
  return (
    <span role="cell" className={cn('truncate', c.end && 'text-end', column === 'pid' && 'font-mono',
      quiet ? 'text-muted-foreground' : 'text-foreground')}>
      {column === 'user' ? <VisibleText text={row.user} /> : c.text(row)}
    </span>
  )
}
