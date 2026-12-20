/* Home: every profile at a glance (docs/DESIGN.md §14). Four equal KPI cards
   (Profiles, CPU, RAM, Disk), a one-line «Continue» strip for the last three
   profiles in use with ⌘K switcher on the right, and a unified Machines card
   with folder tabs and quick actions. With no profiles yet a calm centered
   welcome screen replaces the empty KPI zeros and list. */
import { useEffect, useMemo, useState } from 'react'
import {
  BoxesIcon, CpuIcon, HardDriveDownloadIcon, HardDriveIcon, MemoryStickIcon, PlusIcon, SearchIcon, UploadIcon,
} from 'lucide-react'

import { ImportProfileDialog } from '~/features/bundle'
import { api, type Overview, type ProfileSummary, type UsageSample } from '~/shared/api'
import { num, t, tn } from '~/shared/i18n'
import { useFolders } from '~/shared/folders-store'
import { requestSpotlight } from '~/shared/lib/spotlight'
import { machinesSum, useKeptHistory } from '~/shared/kept-history'
import { useUsage } from '~/shared/lib/use-usage'
import { useProfileOrgPrefs } from '~/shared/profile-org'
import { stateHint, stateTone } from '~/shared/profile-words'
import { useSuppressLocalImageGate } from '~/shared/win-engine-store'
import { AnimatedHeight } from '~/shared/ui/animated-height'
import { Button, InlineButton } from '~/shared/ui/button'
import { Dot } from '~/shared/ui/dot'
import { Panel } from '~/shared/ui/panel'
import { ProfileGlyph } from '~/shared/ui/profile-glyph'
import { ShortcutHint } from '~/shared/ui/shortcut-hint'
import { binaryCeil, niceCeil } from '~/shared/time-chart-model'
import { ProportionBar, StatusSegments } from '~/shared/ui/sparkline'
import { TimeChart } from '~/shared/ui/time-chart'
import { Stat, StatStrip } from '~/shared/ui/stat'
import { Wordmark } from '~/shared/ui/wordmark'

import { MachinesSection } from './OverviewMachines'
import { type Open, byRecentUse } from './overview-stats'
import { useExitAddresses } from './useExitAddress'
import { useOverview } from './useOverview'
import { useProfiles } from './useProfiles'
import { FullText } from '~/shared/ui/hint'
import { memoryText, sizeText } from '~/shared/format'

/** Last used profiles shown in the one-line «Continue» strip. */
const CONTINUE_MAX = 3

/** Checks whether no guest image is installed yet once profiles are ready,
 *  refreshed whenever `imageRev` bumps (matches `ImageGate` startup guard). */
function useMissingImage(ready: boolean, imageRev: number): { missing: boolean; hasRemoteServer: boolean } {
  const [state, setState] = useState({ missing: false, hasRemoteServer: false })
  useEffect(() => {
    if (!ready) return
    let active = true
    Promise.all([api.appSettings(), api.listServers().catch(() => [])]).then(
      ([s, servers]) => {
        if (active) setState({ missing: s.image === null, hasRemoteServer: servers.some(srv => srv.usable) })
      },
      () => {},
    )
    return () => { active = false }
  }, [ready, imageRev])
  return state
}

export function OverviewPage({ onOpen, onNew, onSwitcher, onSetupImage, imageRev = 0 }: {
  onOpen: Open
  onNew: () => void
  onSwitcher: () => void
  onSetupImage?: () => void
  imageRev?: number
}) {
  const { state, reload } = useProfiles()
  const { state: foldersState, folders, reload: reloadFolders } = useFolders()
  const overview = useOverview()
  const { groupBy, sortBy } = useProfileOrgPrefs()
  const [importing, setImporting] = useState(false)
  const suppressLocalImage = useSuppressLocalImageGate()
  const { missing: missingImage, hasRemoteServer } = useMissingImage(state.status === 'ready' && !suppressLocalImage, imageRev)
  const showMissingImage = !suppressLocalImage && missingImage
  const profiles = state.status === 'ready' ? state.profiles : null
  const running = profiles?.filter(p => p.state === 'running').map(p => p.id) ?? []
  const addresses = useExitAddresses(running)
  const data = overview.state.status === 'ready' ? overview.state.value : null
  const error = state.status === 'error' ? { message: state.message, retry: reload }
    : foldersState.status === 'error' ? { message: foldersState.message, retry: reloadFolders }
      : overview.state.status === 'error' ? { message: overview.state.message, retry: overview.reload } : null
  const openSetup = onSetupImage ?? (() => {
    requestSpotlight('settings:guest-image')
    window.location.hash = '#settings/machines'
  })

  const isEmpty = profiles !== null && profiles.length === 0 && !error

  return (
    <div className="flex flex-1 flex-col">
      <AnimatedHeight>
        {showMissingImage ? (
          <div className="pb-6 animate-fade-in motion-reduce:animate-none">
            <Panel flush>
              <div role="status" className="flex flex-wrap items-center justify-between gap-3 px-4 py-2.5 text-xs">
                <div className="flex min-w-0 items-center gap-2">
                  <HardDriveDownloadIcon aria-hidden className="size-4 shrink-0 text-muted-foreground" />
                  <span className="text-foreground">
                    {hasRemoteServer
                      ? t('No local VM runtime installed. Remote servers work without it.')
                      : t('No VM runtime installed yet. Finish setup or connect a remote server.')}
                  </span>
                </div>
                <div className="flex items-center gap-2">
                  {!hasRemoteServer ? (
                    <Button size="xs" variant="outline" onClick={() => { requestSpotlight('settings:servers'); window.location.hash = '#settings/integrations' }}>
                      {t('Connect a remote server')}
                    </Button>
                  ) : null}
                  <Button size="xs" variant={hasRemoteServer ? 'outline' : 'default'} onClick={openSetup}>
                    {hasRemoteServer ? t('Install local runtime') : t('Finish setup')}
                  </Button>
                </div>
              </div>
            </Panel>
          </div>
        ) : null}
      </AnimatedHeight>
      {isEmpty ? (
        <EmptyOverviewState onNew={onNew} onImport={() => setImporting(true)} />
      ) : (
        <div className="flex flex-col gap-6">
          {error ? (
            <Panel className="flex items-center gap-3 text-xs">
              <span className="text-muted-foreground">{error.message}</span>
              <InlineButton tone="muted" onClick={error.retry}>{t('Retry')}</InlineButton>
            </Panel>
          ) : null}
          <KpiStrip profiles={profiles} disk={data?.disk ?? null} />
          {profiles && profiles.length > 0 ? (
            <ContinueStrip profiles={profiles} overview={data} onOpen={onOpen} onSwitcher={onSwitcher} />
          ) : null}
          <MachinesSection profiles={profiles} folders={folders} overview={data} addresses={addresses}
            now={overview.now} groupBy={groupBy} sort={sortBy} onOpen={onOpen} onNew={onNew} onImport={() => setImporting(true)} />
        </div>
      )}
      <ImportProfileDialog open={importing} onOpenChange={setImporting} onImported={id => onOpen(id, 'overview')} />
    </div>
  )
}

/** Calm centered welcome screen when zero profiles exist yet (hides empty 0% KPIs and empty list). */
function EmptyOverviewState({ onNew, onImport }: { onNew: () => void; onImport: () => void }) {
  const openServers = () => {
    requestSpotlight('settings:servers')
    window.location.hash = '#settings/integrations'
  }
  return (
    <div data-overview-empty className="flex flex-1 flex-col items-center justify-center px-4 pt-6 pb-16 animate-fade-in motion-reduce:animate-none">
      <div className="flex w-full max-w-xl flex-col items-center">
        <div className="flex items-center gap-3">
          <Wordmark markOnly size={28} />
          <h1 className="text-2xl font-medium tracking-tight text-foreground">
            {t('Create your first profile')}
          </h1>
        </div>
        <Panel flush className="mt-6 w-full">
          <p className="px-5 pt-4 pb-3 text-sm leading-relaxed text-muted-foreground">
            {t('Each profile runs in its own isolated machine with dedicated browser, files, and secrets.')}
          </p>
          <div className="flex flex-wrap items-center justify-between gap-2 px-3.5 pt-1 pb-3.5">
            <Button size="sm" variant="ghost-muted" onClick={onImport}>
              <UploadIcon aria-hidden />
              {t('Import…')}
            </Button>
            <Button size="sm" variant="default" onClick={onNew}>
              <PlusIcon aria-hidden />
              {t('New profile')}
            </Button>
          </div>
        </Panel>
        <div className="mt-3 flex w-full flex-wrap items-center justify-between gap-x-4 gap-y-1 px-2 text-xs text-muted-foreground">
          <span>{t('Isolated VM · Browser · Vault')}</span>
          <InlineButton tone="muted" onClick={openServers}>
            {t('Connect a remote server')}
          </InlineButton>
        </div>
      </div>
    </div>
  )
}

/** The least a card's scale goes up to: 5 % of the computer, 256 MB. */
const CPU_FLOOR = 5
const MEMORY_FLOOR = 256 * 1024 * 1024

/** A KPI card's chart of all running machines over the last 5 minutes (the
 *  shared `TimeChart`, compact), on a scale just above the highest in it. */
function TotalsChart({ kept, pick, label }: {
  kept: { samples: UsageSample[]; now: number }
  pick: 'cpu' | 'memory'
  label: string
}) {
  const points = kept.samples.flatMap(s => {
    const v = pick === 'cpu' ? s.cpu : s.memory
    return v === undefined ? [] : [{ at: s.at, value: v }]
  })
  const most = Math.max(pick === 'cpu' ? CPU_FLOOR : MEMORY_FLOOR, ...points.map(p => p.value))
  const top = pick === 'cpu' ? niceCeil(most) : binaryCeil(most)
  return <TimeChart points={points} now={kept.now} value={pick === 'cpu' ? 'max' : 'last'} top={top} size="sm" label={label} className="w-full" />
}

/** Four equal KPI cards: Profiles, CPU, RAM, and Disk. */
function KpiStrip({ profiles, disk }: {
  profiles: ProfileSummary[] | null
  disk: { profiles: number; images: number } | null
}) {
  const usage = useUsage()
  const sum = useMemo(() => (usage ? machinesSum(usage) : undefined), [usage])
  const kept = useKeptHistory(null, sum)
  const memory = sum?.memory ?? 0
  const cpu = sum?.cpu ?? 0
  const running = profiles?.filter(p => p.state === 'running').length ?? 0
  const cpuNote = profiles === null
    ? undefined
    : running === 0
      ? t('None running')
      : tn(running, { one: '{n} running', other: '{n} running' })
  const ramNote = profiles === null
    ? undefined
    : running === 0
      ? t('None running')
      : t('Machines')
  return (
    <StatStrip cols={4}>
      <Stat icon={<BoxesIcon aria-hidden />} label={t('Profiles')} hint={t('All your profiles; active ones have their machine on')}
        value={profiles ? num(profiles.length, 0) : null}
        note={profiles ? (
          <span className="inline-flex min-w-0 items-center gap-1.5">
            <Dot tone={running > 0 ? 'ok' : 'off'} />
            <span className="truncate">{tn(running, { one: '{n} active', other: '{n} active' })}</span>
          </span>
        ) : undefined}
        visual={<StatusSegments active={running} total={profiles?.length ?? 0} />} />
      <Stat icon={<CpuIcon aria-hidden />} label={t('CPU')} hint={t('Processor use of all running machines together, over the last 5 minutes')}
        value={usage ? (running === 0 ? '0 %' : `${num(cpu, 1)} %`) : null}
        note={cpuNote}
        visual={<TotalsChart kept={kept} pick="cpu" label={t('Processor over the last 5 minutes')} />} />
      <Stat icon={<MemoryStickIcon aria-hidden />} label={t('RAM')} hint={t('Memory all running machines take from this computer')}
        value={usage ? memoryText(memory) : null}
        note={ramNote}
        visual={<TotalsChart kept={kept} pick="memory" label={t('Memory over the last 5 minutes')} />} />
      <Stat icon={<HardDriveIcon aria-hidden />} label={t('Disk')} hint={t('Space on this computer: profile disks plus kept system images')}
        value={disk ? sizeText(disk.profiles + disk.images) : null}
        note={disk ? [t('profiles {size}', { size: sizeText(disk.profiles) }), t('images {size}', { size: sizeText(disk.images) })] : undefined}
        visual={<ProportionBar primary={disk?.profiles ?? 0} secondary={disk?.images ?? 0} />} />
    </StatStrip>
  )
}

/** One-line strip of the last three used profiles + profile switcher on the right. */
function ContinueStrip({ profiles, overview, onOpen, onSwitcher }: {
  profiles: ProfileSummary[]
  overview: Overview | null
  onOpen: Open
  onSwitcher: () => void
}) {
  const recent = (overview ? byRecentUse(profiles, overview) : profiles).slice(0, CONTINUE_MAX)
  return (
    <section aria-label={t('Continue')} className="flex flex-wrap items-center gap-2">
      <span className="text-xs text-muted-foreground">{t('Continue')}</span>
      <div className="flex min-w-0 flex-1 flex-wrap items-center gap-1.5">
        {recent.map(p => (
          <Button key={p.id} variant="surface" size="compact" onClick={() => onOpen(p.id)}>
            <span className="relative flex shrink-0">
              <ProfileGlyph icon={p.icon} color={p.color} className="size-3.5" />
              <Dot tone={stateTone(p.state, p.exitDown, p.imageOlder)} hint={stateHint(p.state, p.exitDown, p.imageOlder, p)}
                className="absolute -right-0.5 -bottom-0.5" />
            </span>
            <FullText text={p.name} className="max-w-44" />
          </Button>
        ))}
      </div>
      <Button variant="surface" size="compact" onClick={onSwitcher} aria-label={t('Go to a profile')}>
        <SearchIcon aria-hidden />
        <span>{t('Go to a profile')}</span>
        <ShortcutHint action="switcher.open" placement="overlay-top-right" />
      </Button>
    </section>
  )
}
