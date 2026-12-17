/* The top bar's memory item («2.8 GB») and its popover: the memory taken of
   what the machine was given (with a bar), its processor now as a share of
   its own cores, how long it has run, and two charts of the last 5 minutes —
   processor and memory, the shared `TimeChart` — then «Open system settings».
   The charts show the machine's history the app kept (15 minutes, outside the
   page) the moment the popover opens, and move on live: while it is open the
   meter is read each second, back to its usual pace the moment it closes. */
import { GaugeIcon } from 'lucide-react'

import type { ProfileView } from '~/features/profile'
import type { Hardware, Use } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { useFastUsage } from '~/shared/lib/use-usage'
import { uptimeWords } from '~/shared/profile-words'
import { sizeWords } from '~/shared/size-words'
import { machineCpuShare } from '~/shared/cpu-share'
import type { TimePoint } from '~/shared/time-chart-model'
import { Progress } from '~/shared/ui/progress'
import { TimeChart } from '~/shared/ui/time-chart'

import { historyPoints, machineMemoryShare, useKeptHistory } from '~/shared/kept-history'
import { Fact, FactList, FactPopover, PopoverHead } from './TopBarFacts'
import { memoryText } from '~/shared/format'

const percent = (share: number) => t('{n} %', { n: Math.round(share * 100) })

function Chart({ name, value, points, now, kind, label }: {
  name: string
  value: string
  points: TimePoint[]
  now: number
  kind: 'max' | 'last'
  label: string
}) {
  return (
    <div className="flex min-w-0 flex-col gap-1">
      <div className="flex items-baseline justify-between gap-2 text-2xs text-muted-foreground">
        <span>{name}</span>
        <span className="font-medium text-foreground tabular-nums">{value}</span>
      </div>
      <TimeChart points={points} now={now} value={kind} label={label} />
      <span className="text-2xs text-muted-foreground">{t('Last 5 minutes')}</span>
    </div>
  )
}

function MemoryFacts({ profileId, use, hardware, hostCores }: { profileId: string; use: Use; hardware: Hardware; hostCores: number }) {
  useFastUsage()
  const history = useKeptHistory(profileId, use)
  const points = historyPoints(history.samples, hardware, hostCores)
  const memoryShare = machineMemoryShare(use.memory, hardware)
  const cpuShare = use.cpu === undefined ? null : machineCpuShare(use.cpu, hardware.cores, hostCores)
  const memory = memoryText(use.memory)
  const cores = tn(hardware.cores, { one: 'of {n} core', other: 'of {n} cores' })
  return (
    <>
      <FactList>
        <Fact label={t('Memory')}>
          <span className="flex min-w-0 flex-1 flex-col gap-1">
            <span className="tabular-nums">
              {memory} <span className="text-muted-foreground">{t('of {size}', { size: sizeWords(hardware.memoryMib) })}</span>
            </span>
            <Progress value={memoryShare} label={t('Memory in use')} />
          </span>
        </Fact>
        <Fact label={t('Processor')}>
          <span className="tabular-nums">{cpuShare === null ? '—' : percent(cpuShare)}</span>
          <span className="text-muted-foreground">{cores}</span>
        </Fact>
        {use.up !== undefined ? <Fact label={t('Running for')}><span className="tabular-nums">{uptimeWords(use.up)}</span></Fact> : null}
      </FactList>
      <div className="grid grid-cols-2 gap-3 border-t border-border/60 px-3 py-2.5">
        <Chart name={t('Processor')} value={cpuShare === null ? '—' : percent(cpuShare)} points={points.cpu}
          now={history.now} kind="max" label={t('Processor over the last 5 minutes')} />
        <Chart name={t('Memory')} value={memory} points={points.memory} now={history.now} kind="last"
          label={t('Memory over the last 5 minutes')} />
      </div>
    </>
  )
}

/** The memory item and its popover; shown only while the machine runs. */
export function MemoryFact({ profileId, use, hardware, hostCores, onOpenSettings }: {
  profileId: string
  use: Use
  hardware: Hardware
  /** This computer's logical cores (`Usage.cores`; 0 when not told). */
  hostCores: number
  onOpenSettings?: (view: ProfileView) => void
}) {
  return (
    <FactPopover
      fact="ram"
      hint={t('Memory this machine takes from your computer now')}
      label={<span className="tabular-nums">{memoryText(use.memory)}</span>}
      name={t('Memory: {size}', { size: memoryText(use.memory) })}
      title={t('The machine now')}
      className="@max-[760px]/topbar:hidden"
      width="lg"
      head={<PopoverHead icon={<GaugeIcon aria-hidden />} title={t('The machine now')} />}
      foot={onOpenSettings ? {
        icon: <GaugeIcon aria-hidden />,
        label: t('Open system settings'),
        onOpen: () => onOpenSettings('system'),
      } : undefined}
    >
      <MemoryFacts profileId={profileId} use={use} hardware={hardware} hostCores={hostCores} />
    </FactPopover>
  )
}
