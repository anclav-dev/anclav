/* Row 1 of the Control Hub: collapsible 3-card resource strip (CPU / RAM / Disk)
   reusing the Overview's shared KPI card components (`StatStrip`, `Stat`,
   `TimeChart`, `ProportionBar`) with per-profile live data and persisted
   collapsed state (`STORAGE_KEYS.profileMetricsCollapsed`). */
import { useState, type ReactNode } from 'react'
import {
  ChevronDownIcon, ChevronRightIcon, CpuIcon, HardDriveIcon, LockIcon, MemoryStickIcon,
} from 'lucide-react'

import type { ProfileDetail } from '~/shared/api'
import { machineCpuShare } from '~/shared/cpu-share'
import { MIB, memoryText, sizeText } from '~/shared/format'
import { t, tn } from '~/shared/i18n'
import { historyPoints, useKeptHistory } from '~/shared/kept-history'
import { useFastUsage, useUsage } from '~/shared/lib/use-usage'
import { useProfileSummary } from '~/shared/profiles-store'
import { stateWord, uptimeWords } from '~/shared/profile-words'
import { sizeWords } from '~/shared/size-words'
import { readStored, STORAGE_KEYS, writeStored } from '~/shared/storage'
import type { TimePoint } from '~/shared/time-chart-model'
import { Button } from '~/shared/ui/button'
import { ProportionBar } from '~/shared/ui/sparkline'
import { Stat, StatStrip } from '~/shared/ui/stat'
import { TimeChart } from '~/shared/ui/time-chart'
import { VisibleText } from '~/shared/ui/visible-text'

import type { ProfileView } from './profile-view'
import { useDiskUse } from './useDiskUse'

const EMPTY_POINTS: TimePoint[] = []

function readCollapsed(): boolean {
  return readStored(STORAGE_KEYS.profileMetricsCollapsed) === '1'
}

function cpuPercent(cpu: number | undefined, machineCores: number, hostCores: number): string {
  if (cpu === undefined) return '—'
  const share = machineCpuShare(cpu, machineCores, hostCores)
  return t('{n} %', { n: Math.round(share * 100) })
}

type DiskCardData = {
  value: ReactNode | null
  note: ReactNode
  primary: number
  secondary: number
  summaryText: string | null
  hint: string
}

function diskCardData(profile: ProfileDetail, disk: number | null): DiskCardData {
  const isDirectHost = profile.runtimeMode === 'direct_host'
  const isRemote = profile.location !== 'local'
  if (isDirectHost) {
    const label = profile.serverName ? <VisibleText text={profile.serverName} /> : t('Direct VPS')
    return {
      value: label,
      note: t('Direct VPS · 1 profile'),
      primary: 0,
      secondary: 0,
      summaryText: profile.serverName ?? t('Direct VPS'),
      hint: t('This profile runs directly on your server'),
    }
  }
  const capacityText = sizeWords(profile.resources.diskMib)
  const capacityBytes = profile.resources.diskMib * MIB
  const used = disk ?? 0
  const remaining = disk !== null ? Math.max(0, capacityBytes - used) : 0
  const remoteHost = isRemote
    ? (profile.serverName ? <VisibleText text={profile.serverName} /> : t('Remote'))
    : null
  const note = (
    <span className="inline-flex min-w-0 items-center gap-1.5 truncate">
      <span className="truncate">{t('of {size}', { size: capacityText })}</span>
      {remoteHost ? (
        <>
          <span aria-hidden className="shrink-0">·</span>
          <span className="truncate">{remoteHost}</span>
        </>
      ) : null}
      {profile.encrypted ? (
        <span className="inline-flex shrink-0 items-center gap-1 text-foreground/80">
          <LockIcon aria-hidden className="size-3" />
          <span>{t('Encrypted')}</span>
        </span>
      ) : null}
    </span>
  )
  return {
    value: disk !== null ? sizeText(disk) : '—',
    note,
    primary: used,
    secondary: remaining,
    summaryText: disk !== null ? sizeText(disk) : capacityText,
    hint: t('Space this profile takes on disk out of its limit'),
  }
}

/** Compact 1-line inline summary while the cards are collapsed for a running local VM. */
function CollapsedLiveSummary({ profile, diskText }: { profile: ProfileDetail; diskText: string | null }) {
  const usage = useUsage()
  const use = usage?.machines[profile.id]
  const cpu = use ? cpuPercent(use.cpu, profile.hardware.cores, usage?.cores ?? 0) : null
  const mem = use ? memoryText(use.memory) : null
  const parts = [cpu ? `${t('CPU')} ${cpu}` : null, mem, diskText].filter(Boolean)
  if (parts.length === 0) return null
  return <span data-metrics-summary className="truncate text-xs text-muted-foreground tabular-nums">{parts.join(' · ')}</span>
}

/** Expanded live 3-card strip for a running local VM (1/sec fast usage + kept 5 min charts). */
function LiveMetricCards({ profile, disk }: { profile: ProfileDetail; disk: DiskCardData }) {
  useFastUsage(true)
  const usage = useUsage()
  const use = usage?.machines[profile.id]
  const history = useKeptHistory(profile.id, use)
  const hostCores = usage?.cores ?? 0
  const points = historyPoints(history.samples, profile.hardware, hostCores)
  const coresWord = tn(profile.hardware.cores, { one: '{n} core', other: '{n} cores' })
  const cpuValue = usage ? (use ? cpuPercent(use.cpu, profile.hardware.cores, hostCores) : t('{n} %', { n: 0 })) : null
  const cpuNote = use?.up !== undefined ? [coresWord, uptimeWords(use.up)] : coresWord
  const ramValue = usage ? memoryText(use?.memory ?? 0) : null
  const ramNote = t('of {size}', { size: sizeWords(profile.hardware.memoryMib) })

  return (
    <StatStrip cols={3}>
      <Stat
        icon={<CpuIcon aria-hidden />}
        label={t('CPU')}
        hint={t('Processor use of this machine over the last 5 minutes')}
        value={cpuValue}
        note={cpuNote}
        visual={<TimeChart points={points.cpu} now={history.now} value="max" top={1} size="sm" label={t('Processor over the last 5 minutes')} className="w-full" />}
      />
      <Stat
        icon={<MemoryStickIcon aria-hidden />}
        label={t('RAM')}
        hint={t('Memory this machine takes from this computer over the last 5 minutes')}
        value={ramValue}
        note={ramNote}
        visual={<TimeChart points={points.memory} now={history.now} value="last" top={1} size="sm" label={t('Memory over the last 5 minutes')} className="w-full" />}
      />
      <Stat
        icon={<HardDriveIcon aria-hidden />}
        label={t('Disk')}
        hint={disk.hint}
        value={disk.value}
        note={disk.note}
        visual={<ProportionBar primary={disk.primary} secondary={disk.secondary} />}
      />
    </StatStrip>
  )
}

/** Expanded static 3-card strip when stopped, remote, or Direct VPS (zero usage polling). */
function StaticMetricCards({
  profile,
  stateText,
  isRemoteOrDirect,
  disk,
}: {
  profile: ProfileDetail
  stateText: string
  isRemoteOrDirect: boolean
  disk: DiskCardData
}) {
  const isDirectHost = profile.runtimeMode === 'direct_host'
  const coresWord = tn(profile.hardware.cores, { one: '{n} core', other: '{n} cores' })
  const cpuNote: ReactNode = isDirectHost
    ? [coresWord, t('Direct VPS')]
    : isRemoteOrDirect
      ? (
        <span className="inline-flex min-w-0 items-center gap-1 truncate">
          <span className="shrink-0">{coresWord}</span>
          <span aria-hidden className="shrink-0">·</span>
          <span className="truncate">{profile.serverName ? <VisibleText text={profile.serverName} /> : t('Remote')}</span>
        </span>
      )
      : [coresWord, stateText]
  const ramNote = t('of {size}', { size: sizeWords(profile.hardware.memoryMib) })

  return (
    <StatStrip cols={3}>
      <Stat
        icon={<CpuIcon aria-hidden />}
        label={t('CPU')}
        hint={t('Processor use of this machine over the last 5 minutes')}
        value={isRemoteOrDirect ? '—' : t('{n} %', { n: 0 })}
        note={cpuNote}
        visual={<TimeChart points={EMPTY_POINTS} now={0} value="max" top={1} size="sm" label={t('Processor over the last 5 minutes')} className="w-full" />}
      />
      <Stat
        icon={<MemoryStickIcon aria-hidden />}
        label={t('RAM')}
        hint={t('Memory this machine takes from this computer over the last 5 minutes')}
        value={isRemoteOrDirect ? '—' : memoryText(0)}
        note={ramNote}
        visual={<TimeChart points={EMPTY_POINTS} now={0} value="last" top={1} size="sm" label={t('Memory over the last 5 minutes')} className="w-full" />}
      />
      <Stat
        icon={<HardDriveIcon aria-hidden />}
        label={t('Disk')}
        hint={disk.hint}
        value={disk.value}
        note={disk.note}
        visual={<ProportionBar primary={disk.primary} secondary={disk.secondary} />}
      />
    </StatStrip>
  )
}

export function ControlHubStatusGrid({
  profile,
  running,
  visible = true,
  onOpen,
}: {
  profile: ProfileDetail
  running: boolean
  /** False while hidden behind another workspace surface, maximized terminal, or expanded settings. */
  visible?: boolean
  onOpen?: (view: ProfileView) => void
  onOpenNetwork?: () => void
}) {
  const [collapsed, setCollapsed] = useState(readCollapsed)
  const summary = useProfileSummary(profile.id)
  const live = summary ?? profile
  const isDirectHost = profile.runtimeMode === 'direct_host'
  const isRemoteOrDirect = isDirectHost || profile.location !== 'local'
  const hasLocalMeter = running && !isRemoteOrDirect && visible
  const diskBytes = useDiskUse(profile.id, running, !isDirectHost)
  const disk = diskCardData(profile, diskBytes)
  const stateText = stateWord(live.state, live)

  const toggle = () => {
    setCollapsed(prev => {
      const next = !prev
      writeStored(STORAGE_KEYS.profileMetricsCollapsed, next ? '1' : '0')
      return next
    })
  }

  return (
    <section data-control-hub-status aria-label={t('Resources')} className="flex flex-col gap-2">
      <div className="flex min-h-6 items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          <Button
            size="micro"
            variant="ghost-muted"
            data-metrics-toggle
            aria-expanded={!collapsed}
            onClick={toggle}
          >
            {collapsed
              ? <ChevronRightIcon aria-hidden />
              : <ChevronDownIcon aria-hidden />}
            <span>{t('Resources')}</span>
          </Button>
          {collapsed ? (
            hasLocalMeter
              ? <CollapsedLiveSummary profile={profile} diskText={disk.summaryText} />
              : (
                <span data-metrics-summary className="truncate text-xs text-muted-foreground tabular-nums">
                  {isDirectHost ? (
                    profile.serverName ? <VisibleText text={profile.serverName} /> : t('Direct VPS')
                  ) : (
                    [stateText, disk.summaryText].filter(Boolean).join(' · ')
                  )}
                </span>
              )
          ) : null}
        </div>
        {onOpen ? (
          <Button
            size="micro"
            variant="ghost-muted"
            data-metrics-system-link
            onClick={() => onOpen('system')}
          >
            {t('System')}
            <ChevronRightIcon aria-hidden className="size-3" />
          </Button>
        ) : null}
      </div>
      {collapsed ? null : hasLocalMeter ? (
        <LiveMetricCards profile={profile} disk={disk} />
      ) : (
        <StaticMetricCards profile={profile} stateText={stateText} isRemoteOrDirect={isRemoteOrDirect} disk={disk} />
      )}
    </section>
  )
}
