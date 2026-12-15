/* Row 1 of the Control Hub: one calm hairline-divided 2-block VM infrastructure
   strip (`Network` and `System`). Each cell carries a subtle top-right chevron
   and opens its section in Unified Profile Settings. */
import { useEffect, useState, type ReactNode } from 'react'
import { ChevronRightIcon, LockIcon } from 'lucide-react'

import { api, type ExitAddress, type ProfileDetail } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { useUsage } from '~/shared/lib/use-usage'
import { exitDownWords } from '~/shared/network-words'
import { useProfileSummary } from '~/shared/profiles-store'
import { bytesWord, countryName, exitLabel, usageWords } from '~/shared/profile-words'
import { sizeWords } from '~/shared/size-words'
import { Dot, type DotTone } from '~/shared/ui/dot'
import { ListRowButton } from '~/shared/ui/list-row'
import { VisibleText } from '~/shared/ui/visible-text'

import { flagOf } from './overview-words'
import type { ProfileView } from './profile-view'
import { useDiskUse } from './useDiskUse'

function useExitAddress(id: string, asking: boolean): ExitAddress | null {
  const [found, setFound] = useState<{ id: string; addr: ExitAddress | null } | null>(null)
  useEffect(() => {
    if (!asking) return
    let live = true
    api.exitAddress(id, false).then(
      addr => { if (live) setFound({ id, addr }) },
      () => { if (live) setFound({ id, addr: null }) },
    )
    return () => { live = false }
  }, [id, asking])
  return asking && found?.id === id ? found.addr : null
}

function StatusCell({
  block,
  label,
  dot,
  primary,
  secondary,
  onClick,
}: {
  block: string
  label: string
  dot?: DotTone
  primary: ReactNode
  secondary: ReactNode
  onClick: () => void
}) {
  return (
    <ListRowButton
      flush
      data-status-block={block}
      onClick={onClick}
      className="group h-auto flex-col items-start justify-start gap-1 px-4 py-3 text-left transition-[background-color,scale,transform] duration-press ease-out active:scale-[0.99] motion-reduce:transition-none motion-reduce:transform-none motion-reduce:active:scale-100"
    >
      <span className="flex w-full items-center gap-1.5 text-2xs font-medium text-muted-foreground">
        {dot !== undefined ? <Dot tone={dot} className="shrink-0" /> : null}
        <span className="truncate">{label}</span>
        <ChevronRightIcon aria-hidden className="ms-auto size-3.5 shrink-0 text-muted-foreground/60 transition-transform duration-hover ease-out group-hover:translate-x-0.5 motion-reduce:transition-none motion-reduce:transform-none" />
      </span>
      <span className="w-full truncate text-sm font-medium text-foreground tabular-nums">
        {primary}
      </span>
      <span className="flex w-full min-w-0 items-center gap-1.5 truncate text-xs text-muted-foreground tabular-nums">
        {secondary}
      </span>
    </ListRowButton>
  )
}

function networkHealthTail(
  profile: ProfileDetail,
  exitDown: string | undefined,
  pinMismatch: ProfileDetail['pinMismatch'],
): { tone: DotTone; text: string } {
  if (profile.check && !profile.check.ok) {
    return { tone: 'broken', text: tn(profile.check.findings.length, { one: '{n} leak', other: '{n} leaks' }) }
  }
  if (pinMismatch) return { tone: 'attention', text: t('Pinned exit mismatch') }
  if (exitDown) return { tone: 'attention', text: exitDownWords(exitDown) }
  if (profile.location === 'local' && profile.hostBuildMode === 'full') {
    return { tone: 'attention', text: t('Host access: Full') }
  }
  if (profile.check) return { tone: 'ok', text: t('0 leaks') }
  return { tone: 'ok', text: t('Isolated') }
}

function networkCellData(
  profile: ProfileDetail,
  running: boolean,
  exitDown: string | undefined,
  pinMismatch: ProfileDetail['pinMismatch'],
  addr: ExitAddress | null,
): { dot: DotTone; primary: string; secondary: ReactNode } {
  const kind = profile.exitView?.kind ?? profile.exit
  const flag = running ? flagOf(addr?.country) : null
  const exitPrimary = kind === 'none'
    ? exitLabel('none')
    : running && addr?.country
      ? kind === 'tor'
        ? (flag ? `${flag} ${exitLabel('tor')}` : exitLabel('tor'))
        : (flag ? `${flag} ${countryName(addr.country)}` : countryName(addr.country))
      : kind === 'system'
        ? t('Direct')
        : exitLabel(kind)

  if (!running) {
    const endpoint = profile.exitView?.endpoint
    return {
      dot: 'off',
      primary: exitPrimary,
      secondary: kind === 'none'
        ? t('No internet access')
        : endpoint
          ? (
            <>
              <span className="truncate font-mono"><VisibleText text={endpoint} /></span>
              <span aria-hidden className="shrink-0">·</span>
              <span className="shrink-0">{t('Stopped')}</span>
            </>
          )
          : t('Stopped'),
    }
  }

  const health = networkHealthTail(profile, exitDown, pinMismatch)
  if (pinMismatch || exitDown) {
    return { dot: 'attention', primary: t('Unreachable'), secondary: health.text }
  }
  if (kind === 'none') {
    return {
      dot: health.tone === 'ok' ? 'off' : health.tone,
      primary: exitLabel('none'),
      secondary: `${t('No internet access')} · ${health.text}`,
    }
  }
  const secondary = addr?.ip ? (
    <>
      <span className="truncate font-mono"><VisibleText text={addr.ip} /></span>
      <span aria-hidden className="shrink-0">·</span>
      <span className="shrink-0">{health.text}</span>
    </>
  ) : (
    <span className="truncate">{health.text}</span>
  )
  return { dot: health.tone, primary: exitPrimary, secondary }
}

/** Subscribes to the 2 s usage poller only while the machine is running. */
function LiveSystemPrimary({ profileId, fallback }: { profileId: string; fallback: string }) {
  const memUse = useUsage()?.machines[profileId]
  return <>{memUse ? usageWords(memUse) : fallback}</>
}

export function ControlHubStatusGrid({
  profile,
  running,
  onOpen,
  onOpenNetwork,
}: {
  profile: ProfileDetail
  running: boolean
  onOpen: (view: ProfileView) => void
  onOpenNetwork: () => void
}) {
  const summary = useProfileSummary(profile.id)
  const live = summary ?? profile
  const isDirectHost = profile.runtimeMode === 'direct_host'
  const exitKind = profile.exitView?.kind ?? profile.exit
  const exitAddr = useExitAddress(profile.id, running && (isDirectHost || exitKind !== 'none'))
  const disk = useDiskUse(profile.id, !isDirectHost && running)

  const networkCell = isDirectHost
    ? {
        dot: (running ? 'ok' : 'off') as DotTone,
        primary: running && exitAddr?.ip
          ? <VisibleText text={exitAddr.ip} />
          : (profile.serverName ? <VisibleText text={profile.serverName} /> : t('Direct VPS')),
        secondary: t('Direct VPS network · Host Vault proxy'),
      }
    : networkCellData(profile, running, live.exitDown, live.pinMismatch, exitAddr)

  const configuredSystem = t('{cores} vCPU · {ram}', {
    cores: profile.hardware.cores,
    ram: sizeWords(profile.hardware.memoryMib),
  })
  const systemPrimary = isDirectHost
    ? (profile.serverName ? <VisibleText text={profile.serverName} /> : t('Direct VPS'))
    : running
      ? <LiveSystemPrimary profileId={profile.id} fallback={configuredSystem} />
      : configuredSystem
  const diskLabel = disk !== null
    ? t('{size} disk', { size: bytesWord(disk) })
    : t('{size} disk', { size: sizeWords(profile.resources.diskMib) })
  const remoteHost = profile.location !== 'local'
    ? (profile.serverName ? <VisibleText text={profile.serverName} /> : t('Remote'))
    : null

  return (
    <section
      data-control-hub-status
      aria-label={t('Status')}
      className="grid grid-cols-1 overflow-hidden rounded-2xl stage-panel stage-panel-split sm:grid-cols-2"
    >
      <StatusCell
        block="network"
        label={t('Network')}
        dot={networkCell.dot}
        primary={networkCell.primary}
        secondary={networkCell.secondary}
        onClick={onOpenNetwork}
      />
      <StatusCell
        block="system"
        label={t('System')}
        primary={systemPrimary}
        secondary={isDirectHost ? (
          <span className="truncate">{t('Direct VPS · 1 profile')}</span>
        ) : (
          <>
            <span className="truncate">{diskLabel}</span>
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
          </>
        )}
        onClick={() => onOpen('system')}
      />
    </section>
  )
}
