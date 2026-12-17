/* The machine's processor and memory above its processes: what they are now
   (from the machine's own sample, with its busiest process) and the last 5
   minutes as the app's one chart (`TimeChart`). The minutes come from the
   history the app keeps of each machine on this computer (`useKeptHistory`,
   read each second while shown), so the past shows the moment the section
   opens; a machine the app keeps none of (a Direct VPS) draws from the
   samples since the list opened. */
import { CpuIcon, MemoryStickIcon } from 'lucide-react'

import type { Hardware, ProcessSample, Use } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { useFastUsage, useUsage } from '~/shared/lib/use-usage'
import { historyPoints, useKeptHistory } from '~/shared/kept-history'
import type { TimePoint } from '~/shared/time-chart-model'
import { StatCard } from '~/shared/ui/stat'
import { SEP } from '~/shared/ui/summary-row'
import { TimeChart } from '~/shared/ui/time-chart'
import { VisibleText } from '~/shared/ui/visible-text'

import { memoryText } from '~/shared/format'
import { busiest, cpuWord, machineCpuShare, memoryShare, percentWord } from './process-table'
import type { Processes } from './useProcesses'

type Lines = { cpu: TimePoint[]; memory: TimePoint[]; now: number }

export function ProcessCharts({ profileId, hardware, processes }: {
  profileId: string
  /** What the machine has; none for a Direct VPS. */
  hardware: Hardware | null
  processes: Processes
}) {
  useFastUsage()
  const usage = useUsage()
  const use = usage?.machines[profileId]
  return use && hardware
    ? <KeptCharts profileId={profileId} use={use} hardware={hardware} hostCores={usage.cores ?? 0} sample={processes.sample} />
    : <Cards sample={processes.sample} lines={{ cpu: processes.cpu, memory: processes.memory, now: processes.at }} />
}

function KeptCharts({ profileId, use, hardware, hostCores, sample }: {
  profileId: string
  use: Use
  hardware: Hardware
  hostCores: number
  sample: ProcessSample | null
}) {
  const history = useKeptHistory(profileId, use)
  const points = historyPoints(history.samples, hardware, hostCores)
  return <Cards sample={sample} lines={{ ...points, now: history.now }} />
}

function Cards({ sample, lines }: { sample: ProcessSample | null; lines: Lines }) {
  return (
    <div className="grid gap-4 sm:grid-cols-2">
      <StatCard icon={<CpuIcon aria-hidden />} title={t('Processor')}
        value={sample ? percentWord(machineCpuShare(sample)) : null}
        unit={sample ? tn(sample.cores, { one: 'of {n} core', other: 'of {n} cores' }) : undefined}
        note={sample ? <VisibleText text={cpuNote(sample)} /> : null}>
        <TimeChart points={lines.cpu} now={lines.now} value="max" label={t('Processor over the last 5 minutes')} />
        <span className="text-2xs text-muted-foreground">{t('Last 5 minutes')}</span>
      </StatCard>
      <StatCard icon={<MemoryStickIcon aria-hidden />} title={t('Memory')}
        value={sample ? memoryText(sample.memoryUsed) : null}
        unit={sample ? t('of {total}', { total: memoryText(sample.memoryTotal) }) : undefined}
        note={sample ? <VisibleText text={memoryNote(sample)} /> : null}>
        <TimeChart points={lines.memory} now={lines.now} value="last" label={t('Memory over the last 5 minutes')} />
        <span className="text-2xs text-muted-foreground">{t('Last 5 minutes')}</span>
      </StatCard>
    </div>
  )
}

function cpuNote(s: ProcessSample): string {
  const count = tn(s.processes.length, { one: '{n} process', other: '{n} processes' })
  const top = busiest(s.processes, p => p.cpu)
  return top ? `${count}${SEP}${t('busiest {name} {cpu}', { name: top.name, cpu: cpuWord(top.cpu) })}` : count
}

function memoryNote(s: ProcessSample): string {
  const used = t('{n} in use', { n: percentWord(memoryShare(s)) })
  const top = busiest(s.processes, p => p.memory)
  return top ? `${used}${SEP}${t('most {name} {memory}', { name: top.name, memory: memoryText(top.memory) })}` : used
}
