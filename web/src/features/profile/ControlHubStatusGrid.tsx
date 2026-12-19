/* Row 1 of the Control Hub: collapsible 3-card resource strip (CPU / RAM / Disk)
   reusing the Overview's shared KPI card components (`StatStrip`, `Stat`,
   `TimeChart`, `ProportionBar`) with per-profile live data and persisted
   collapsed state (`STORAGE_KEYS.profileMetricsCollapsed`). */
import type { ReactNode } from 'react'
import {
  ChevronRightIcon, CpuIcon, HardDriveIcon, LockIcon, MemoryStickIcon,
} from 'lucide-react'

import type { ProfileDetail } from '~/shared/api'
import { machineCpuShare } from '~/shared/cpu-share'
import { MIB, memoryText, sizeText } from '~/shared/format'
import { t, tn } from '~/shared/i18n'
import { historyPoints, useKeptHistory } from '~/shared/kept-history'
import { useFastUsage, useUsage } from '~/shared/lib/use-usage'
import { useProfileSummary } from '~/shared/profiles-store'
import { stateWord, uptimeWords } from '~/shared/profile-words'
import { safeServerAlias, serverDisplayName } from '~/shared/server-words'
import { sizeWords } from '~/shared/size-words'
import { STORAGE_KEYS } from '~/shared/storage'
import type { TimePoint } from '~/shared/time-chart-model'
import { Button } from '~/shared/ui/button'
import { ProportionBar } from '~/shared/ui/sparkline'
import { Stat, StatStrip } from '~/shared/ui/stat'
import { TimeChart } from '~/shared/ui/time-chart'
import { VisibleText } from '~/shared/ui/visible-text'

import { ControlHubSection } from './ControlHubSection'
import type { ProfileView } from './profile-view'
import { useDiskUse } from './useDiskUse'

const EMPTY_POINTS: TimePoint[] = []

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

function directHostDiskCardData(profile: ProfileDetail): DiskCardData {
  const used = profile.serverDiskUsedBytes
  const total = profile.serverDiskTotalBytes
  const free = profile.serverDiskFreeBytes
  const hint = t('Disk space used on the server hosting this profile')
  if (used !== undefined && total !== undefined && total > 0) {
    return {
      value: sizeText(used),
      note: (
        <span className="inline-flex min-w-0 items-center gap-1.5 truncate">
          <span className="truncate">{t('of {size}', { size: sizeText(total) })}</span>
          <span aria-hidden className="shrink-0">·</span>
          <span className="shrink-0">{t('Direct VPS')}</span>
        </span>
      ),
      primary: used,
      secondary: Math.max(0, total - used),
      summaryText: sizeText(used),
      hint,
    }
  }
  if (free !== undefined) {
    const freeLabel = t('{size} free', { size: sizeText(free) })
    return {
      value: freeLabel,
      note: t('Direct VPS'),
      primary: 0,
      secondary: free,
      summaryText: freeLabel,
      hint,
    }
  }
  return {
    value: '—',
    note: t('Direct VPS · check server to read disk'),
    primary: 0,
    secondary: 0,
    summaryText: null,
    hint,
  }
}

function diskCardData(profile: ProfileDetail, disk: number | null): DiskCardData {
  const isDirectHost = profile.runtimeMode === 'direct_host'
  const isRemote = profile.location !== 'local'
  if (isDirectHost) return directHostDiskCardData(profile)
  const capacityText = sizeWords(profile.resources.diskMib)
  const capacityBytes = profile.resources.diskMib * MIB
  const serverUsed = isRemote && disk === null ? profile.serverDiskUsedBytes : undefined
  const serverTotal = isRemote && disk === null ? profile.serverDiskTotalBytes : undefined
  const serverFree = isRemote && disk === null ? profile.serverDiskFreeBytes : undefined
  const hasServerPair = serverUsed !== undefined && serverTotal !== undefined && serverTotal > 0
  const used = disk ?? (hasServerPair ? serverUsed : 0)
  const remaining = disk !== null
    ? Math.max(0, capacityBytes - used)
    : hasServerPair
      ? Math.max(0, serverTotal - serverUsed)
      : (serverFree ?? 0)
  const safeHost = isRemote ? safeServerAlias(profile.serverName) : null
  const remoteHost = isRemote
    ? (safeHost ? <VisibleText text={safeHost} /> : t('Remote server'))
    : null
  const limitLabel = hasServerPair
    ? t('of {size}', { size: sizeText(serverTotal) })
    : t('of {size}', { size: capacityText })
  const note = (
    <span className="inline-flex min-w-0 items-center gap-1.5 truncate">
      <span className="truncate">{limitLabel}</span>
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
  const displayValue = disk !== null
    ? sizeText(disk)
    : hasServerPair
      ? sizeText(serverUsed)
      : serverFree !== undefined
        ? t('{size} free', { size: sizeText(serverFree) })
        : '—'
  return {
    value: displayValue,
    note,
    primary: used,
    secondary: remaining,
    summaryText: displayValue !== '—' ? displayValue : capacityText,
    hint: isRemote
      ? t('Disk space used on the server hosting this profile')
      : t('Space this profile takes on disk out of its limit'),
  }
}

/** Compact 1-line inline summary while the cards are collapsed for a running local VM. */
function CollapsedLiveSummary({ profile, diskText }: { profile: ProfileDetail; diskText: string | null }) {
  const usage = useUsage()
  const use = usage?.machines[profile.id]
  const cpu = use ? cpuPercent(use.cpu, profile.hardware.cores, usage?.cores ?? 0) : null
  const mem = use ? memoryText(use.memory) : null
  const parts = [cpu ? `${t('CPU')} ${cpu}` : null, mem, diskText].filter(Boolean)
  return parts.length > 0 ? <>{parts.join(' · ')}</> : null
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
          <span className="truncate"><VisibleText text={serverDisplayName(profile.serverName, t('Remote server'))} /></span>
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
  const summary = useProfileSummary(profile.id)
  const live = summary ?? profile
  const isDirectHost = profile.runtimeMode === 'direct_host'
  const isRemoteOrDirect = isDirectHost || profile.location !== 'local'
  const hasLocalMeter = running && !isRemoteOrDirect && visible
  const diskBytes = useDiskUse(profile.id, running, !isDirectHost)
  const disk = diskCardData(profile, diskBytes)
  const stateText = stateWord(live.state, live)
  const staticSummary = [stateText, disk.summaryText ?? (isDirectHost ? t('Direct VPS') : null)]
    .filter(Boolean)
    .join(' · ')

  return (
    <ControlHubSection
      data-control-hub-status
      title={t('Resources')}
      storageKey={STORAGE_KEYS.profileMetricsCollapsed}
      toggleDataAttr="data-metrics-toggle"
      summaryDataAttr="data-metrics-summary"
      summary={hasLocalMeter
        ? <CollapsedLiveSummary profile={profile} diskText={disk.summaryText} />
        : (staticSummary || null)}
      headerAction={onOpen ? (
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
    >
      {hasLocalMeter ? (
        <LiveMetricCards profile={profile} disk={disk} />
      ) : (
        <StaticMetricCards profile={profile} stateText={stateText} isRemoteOrDirect={isRemoteOrDirect} disk={disk} />
      )}
    </ControlHubSection>
  )
}
