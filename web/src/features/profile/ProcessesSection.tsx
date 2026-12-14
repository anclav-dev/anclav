/* A profile's «Processes» (IDEAS.md, the machine's task manager): on top
   the machine's processor and memory now with their last minute as live
   charts scaled to what the minute held (docs/DESIGN.md §14), then every process in one card — searched,
   sorted by any column, ended on the person's ask. Read only while the
   section is shown (`useProcesses`). Ending asks first; a process still
   there a few seconds after it was asked to end is offered to be ended at
   once. A stopped machine shows one quiet row with «Start». */
import { useEffect, useState } from 'react'
import { CpuIcon, ListTreeIcon, MemoryStickIcon } from 'lucide-react'

import { api, errorMessage, type ProcessRow, type ProcessSample, type ProfileDetail } from '~/shared/api'
import { startMachineWithCheck } from '~/shared/start-resources'
import { t, tn } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { showError } from '~/shared/ui/error-toast'
import { SearchInput } from '~/shared/ui/input-group'
import { LiveArea } from '~/shared/ui/live-area'
import { Panel, PanelHeader } from '~/shared/ui/panel'
import { RowsSkeleton } from '~/shared/ui/skeleton'
import { StatCard } from '~/shared/ui/stat'
import { SEP } from '~/shared/ui/summary-row'
import { VisibleText } from '~/shared/ui/visible-text'

import { ProcessList } from './ProcessList'
import {
  DEFAULT_SORT, type Sort, busiest, cpuWord, machineCpuShare, memoryShare, memoryWord, percentWord, shownRows,
} from './process-table'
import { HISTORY, useProcesses } from './useProcesses'

/** How long a process asked to end has before «End at once» is offered. */
const GRACE_MS = 3000
const SKELETON_ROWS = 8
/** The least the charts' scales go up to: a machine this idle reads as idle. */
const CPU_FLOOR = 0.05
const MEMORY_FLOOR = 256 * 1024 * 1024

type Ending = { row: ProcessRow; stage: 'ask' | 'stuck' }

export function ProcessesSection({ profile }: { profile: ProfileDetail }) {
  const running = profile.state === 'running'
  const { sample, cpu, memory, error } = useProcesses(profile.id, running)
  const [query, setQuery] = useState('')
  const [sort, setSort] = useState<Sort>(DEFAULT_SORT)
  const { ending, ask, kill, close } = useEnding(profile.id, sample)
  if (!running) return <StoppedRow id={profile.id} />
  const rows = sample ? shownRows(sample.processes, query, sort) : null
  const total = sample?.processes.length ?? 0
  return (
    <div className="flex flex-col gap-6">
      <div className="grid gap-4 sm:grid-cols-2">
        <StatCard icon={<CpuIcon aria-hidden />} title={t('Processor')}
          value={sample ? percentWord(machineCpuShare(sample)) : null}
          unit={sample ? tn(sample.cores, { one: 'of {n} core', other: 'of {n} cores' }) : undefined}
          note={sample ? <VisibleText text={cpuNote(sample)} /> : null}>
          <LiveArea points={cpu} slots={HISTORY} floor={CPU_FLOOR} label={t('Processor over the last minute')}
            scaleLabel={top => t('up to {value}', { value: percentWord(top) })} />
        </StatCard>
        <StatCard icon={<MemoryStickIcon aria-hidden />} title={t('Memory')}
          value={sample ? memoryWord(sample.memoryUsed) : null}
          unit={sample ? t('of {total}', { total: memoryWord(sample.memoryTotal) }) : undefined}
          note={sample ? <VisibleText text={memoryNote(sample)} /> : null}>
          <LiveArea points={memory} slots={HISTORY} floor={MEMORY_FLOOR} rounding="binary" label={t('Memory over the last minute')}
            scaleLabel={top => t('up to {value}', { value: memoryWord(top) })} />
        </StatCard>
      </div>
      <Panel flush>
        <PanelHeader className="mb-0 px-4 py-3" icon={<ListTreeIcon aria-hidden />} title={t('Processes')}
          hint={sample ? countWords(rows?.length ?? 0, total, query) : null}
          actions={<SearchInput size="sm" className="w-56" value={query} placeholder={t('Search processes')}
            aria-label={t('Search processes')} onChange={e => setQuery(e.target.value)} />} />
        {error ? (
          <div className="flex min-h-11 items-center gap-2 border-t border-border/60 px-4 text-xs text-muted-foreground">
            {errorMessage(error)}
          </div>
        ) : !rows ? (
          <div className="border-t border-border/60 px-4 py-2"><RowsSkeleton rows={SKELETON_ROWS} label={t('Loading processes')} /></div>
        ) : rows.length === 0 ? (
          <div className="flex min-h-11 items-center border-t border-border/60 px-4 text-xs text-muted-foreground">
            <VisibleText text={t('No process matches «{q}»', { q: query.trim() })} />
          </div>
        ) : (
          <ProcessList rows={rows} sort={sort} onSort={setSort} onEnd={ask} onKill={row => kill(row)} />
        )}
      </Panel>
      <ConfirmDialog open={ending?.stage === 'ask'} destructive
        title={<VisibleText text={t('End «{name}»?', { name: ending?.row.name ?? '' })} />}
        action={t('End process')} onClose={close} onConfirm={() => { if (ending) kill(ending.row, false) }}>
        {t('The process is asked to end and can save its work first.')}
      </ConfirmDialog>
      <ConfirmDialog open={ending?.stage === 'stuck'} destructive cancel={t('Wait')}
        title={<VisibleText text={t('«{name}» is still running', { name: ending?.row.name ?? '' })} />}
        action={t('End at once')} onClose={close} onConfirm={() => { if (ending) kill(ending.row, true) }}>
        {t('It did not end when asked. Ended at once, it loses what it has not saved.')}
      </ConfirmDialog>
    </div>
  )
}

/** Asking a process to end, and offering to end it at once when it stays. */
function useEnding(profileId: string, sample: ProcessSample | null) {
  const [ending, setEnding] = useState<Ending | null>(null)
  const [waiting, setWaiting] = useState<{ row: ProcessRow; since: number } | null>(null)
  const alive = (row: ProcessRow) => sample?.processes.some(p => p.pid === row.pid && p.started === row.started) ?? false
  const stillThere = waiting !== null && alive(waiting.row)
  useEffect(() => {
    if (!waiting || !stillThere) return
    const left = Math.max(0, waiting.since + GRACE_MS - Date.now())
    const timer = setTimeout(() => {
      setWaiting(null)
      setEnding(e => e ?? { row: waiting.row, stage: 'stuck' })
    }, left)
    return () => clearTimeout(timer)
  }, [waiting, stillThere])
  const kill = (row: ProcessRow, force = true) => {
    setEnding(null)
    api.signalProcess(profileId, row.pid, row.started, force).then(outcome => {
      if (outcome === 'protected') showError(new Error(t('This process keeps the machine running and cannot be ended.')))
      else if (outcome === 'failed') showError(new Error(t('The process could not be ended.')))
      else if (outcome === 'sent' && !force) setWaiting({ row, since: Date.now() })
    }, showError)
  }
  return {
    ending,
    ask: (row: ProcessRow) => setEnding({ row, stage: 'ask' }),
    kill,
    close: () => setEnding(null),
  }
}

function cpuNote(s: ProcessSample): string {
  const count = tn(s.processes.length, { one: '{n} process', other: '{n} processes' })
  const top = busiest(s.processes, p => p.cpu)
  return top ? `${count}${SEP}${t('busiest {name} {cpu}', { name: top.name, cpu: cpuWord(top.cpu) })}` : count
}

function memoryNote(s: ProcessSample): string {
  const used = t('{n} in use', { n: percentWord(memoryShare(s)) })
  const top = busiest(s.processes, p => p.memory)
  return top ? `${used}${SEP}${t('most {name} {memory}', { name: top.name, memory: memoryWord(top.memory) })}` : used
}

function countWords(shown: number, total: number, query: string): string {
  return query.trim() && shown !== total
    ? t('{shown} of {total}', { shown, total })
    : tn(total, { one: '{n} process', other: '{n} processes' })
}

function StoppedRow({ id }: { id: string }) {
  return (
    <Panel flush>
      <div className="flex min-h-11 items-center justify-between gap-3 px-4 text-sm text-muted-foreground">
        {t('The machine is stopped: nothing runs in it.')}
        <Button size="xs" variant="outline" onClick={() => { startMachineWithCheck(id).catch(showError) }}>{t('Start')}</Button>
      </div>
    </Panel>
  )
}
