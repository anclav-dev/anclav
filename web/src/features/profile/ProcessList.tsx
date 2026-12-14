/* The machine's processes as one card of aligned columns: the name (its
   arguments quieter after it), the user, CPU, memory, how long it has run
   and its pid; numbers at the right, in tabular figures. A heading sorts by
   its column. The system's processes read quieter; the ones that keep the
   machine running carry a lock and no way to end them. «End process» shows
   on the row under the pointer (and in its right-click menu); rows keep
   their places while the pointer is over the list, so the one aimed at
   does not move away. */
import { useRef, useState } from 'react'
import { LockIcon, OctagonXIcon } from 'lucide-react'

import type { ProcessRow } from '~/shared/api'
import { cn } from '~/shared/lib/cn'
import { t } from '~/shared/i18n'
import { IconButton } from '~/shared/ui/button'
import { useContextItems } from '~/shared/ui/context-menu'
import { NearView } from '~/shared/ui/near-view'
import { SortHead } from '~/shared/ui/sort-head'
import { VisibleText } from '~/shared/ui/visible-text'

import { type Sort, type SortKey, cpuWord, keepOrder, memoryWord, nextSort, upWord } from './process-table'

/** The columns: name, user, CPU, memory, time, pid, the row's action. */
const GRID = 'grid grid-cols-[minmax(0,1fr)_6rem_4.5rem_5rem_4.5rem_3.5rem_1.5rem] items-center gap-x-3'
/** Rows mounted together: a long list keeps only a screenful or two. */
const CHUNK = 40
const ROW_PX = 28

const COLUMNS: { key: SortKey; label: string; end?: boolean }[] = [
  { key: 'name', label: t('Name') },
  { key: 'user', label: t('User') },
  { key: 'cpu', label: t('CPU'), end: true },
  { key: 'memory', label: t('Memory'), end: true },
  { key: 'up', label: t('Time'), end: true },
  { key: 'pid', label: t('PID'), end: true },
]

export function ProcessList({ rows, sort, onSort, onEnd, onKill }: {
  /** Searched and sorted. */
  rows: ProcessRow[]
  sort: Sort
  onSort: (s: Sort) => void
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
      { label: t('End process'), run: () => onEnd(row) },
      { label: t('End at once'), danger: true, run: () => onKill(row) },
    ]
  })
  const chunks: ProcessRow[][] = []
  for (let i = 0; i < shown.length; i += CHUNK) chunks.push(shown.slice(i, i + CHUNK))
  return (
    <div role="table" aria-label={t('Processes')} className="flex min-w-0 flex-col">
      <div role="row" className={cn(GRID, 'h-8 border-y border-border/60 px-4')}>
        {COLUMNS.map(c => (
          <SortHead key={c.key} label={c.label} active={sort.key === c.key} direction={sort.direction}
            align={c.end ? 'end' : 'start'} onSort={() => onSort(nextSort(sort, c.key))} />
        ))}
        <span role="columnheader" aria-label={t('Actions')} />
      </div>
      <div ref={list} role="rowgroup" className="flex flex-col py-1"
        onMouseEnter={() => setHeld(rows.map(r => r.pid))} onMouseLeave={() => setHeld(null)}>
        {chunks.map((chunk, i) => (
          <NearView key={i} estimate={chunk.length * ROW_PX}>
            {chunk.map(r => <Row key={`${r.pid}:${r.started}`} row={r} onEnd={onEnd} />)}
          </NearView>
        ))}
      </div>
    </div>
  )
}

function Row({ row: r, onEnd }: { row: ProcessRow; onEnd: (row: ProcessRow) => void }) {
  const quiet = r.kind !== 'user'
  return (
    <div role="row" data-pid={r.pid}
      className={cn(GRID, 'group/row h-7 px-4 text-xs tabular-nums transition-colors duration-hover any-hover:hover:bg-accent/60')}>
      <span role="cell" className="flex min-w-0 items-center gap-1.5">
        <span className={cn('truncate', quiet ? 'text-muted-foreground' : 'font-medium text-foreground')}>
          <VisibleText text={r.name} />
        </span>
        {r.kind === 'protected'
          ? <LockIcon role="img" aria-label={t('Keeps the machine running')} className="size-3 shrink-0 text-muted-foreground" />
          : null}
        {r.args ? (
          <span className="min-w-0 flex-1 truncate font-mono text-muted-foreground/70">
            <VisibleText text={r.args} />
          </span>
        ) : null}
      </span>
      <span role="cell" className="truncate text-muted-foreground"><VisibleText text={r.user} /></span>
      <span role="cell" className={cn('text-end', r.cpu > 0 ? 'text-foreground' : 'text-muted-foreground')}>{cpuWord(r.cpu)}</span>
      <span role="cell" className="text-end text-foreground">{memoryWord(r.memory)}</span>
      <span role="cell" className="text-end text-muted-foreground">{upWord(r.up)}</span>
      <span role="cell" className="text-end font-mono text-muted-foreground">{r.pid}</span>
      <span role="cell" className="flex justify-end">
        {r.kind === 'protected' ? null : (
          <span className="opacity-0 transition-opacity duration-hover group-hover/row:opacity-100 group-focus-within/row:opacity-100">
            <IconButton size="icon-micro" label={t('End process')} onClick={() => onEnd(r)}>
              <OctagonXIcon aria-hidden />
            </IconButton>
          </span>
        )}
      </span>
    </div>
  )
}
