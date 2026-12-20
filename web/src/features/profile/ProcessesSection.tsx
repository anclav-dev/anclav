/* A profile's «Processes» (IDEAS.md, the machine's task manager, laid out as
   Activity Monitor): on top the machine's processor and memory now with the
   last 5 minutes (`ProcessCharts`, which the person may hide), then every
   process in one card with its views CPU · Memory · Disk · Network
   (`ProcessMonitor`) — searched, sorted, its columns arranged, ended on the
   person's ask, or opened in a window of its own. Read only while the
   section is shown (`useProcesses`), with the shown view's costlier numbers
   only. A stopped machine shows one quiet row with «Start». */
import { useState } from 'react'

import { api, type ProfileDetail } from '~/shared/api'
import { startMachineWithCheck } from '~/shared/start-resources'
import { t } from '~/shared/i18n'
import { showError } from '~/shared/ui/error-toast'
import { Panel } from '~/shared/ui/panel'
import { StartButton } from '~/shared/ui/start-button'
import { isWindowsDesktop } from '~/shared/win-bridge'

import { ProcessCharts } from './ProcessCharts'
import { EndingDialogs } from './ProcessEnding'
import { useEnding } from './useEnding'
import { detailsOf, readChartsShown, readTab, writeChartsShown, writeTab, type MonitorPlace } from './process-layout'
import { useProcessLayouts } from './useProcessLayouts'
import type { ProcessTab } from './process-columns'
import { ProcessMonitor } from './ProcessMonitor'
import { useProcesses } from './useProcesses'

/** The monitor with its charts, for `place`: the profile's page or its window. */
export function ProcessesView({ profileId, hardware, running, place }: {
  profileId: string
  /** What the machine has; `null` for a Direct VPS, which has no machine. */
  hardware: ProfileDetail['hardware'] | null
  running: boolean
  place: MonitorPlace
}) {
  const [tab, setTab] = useState<ProcessTab>(() => readTab())
  const [charts, setCharts] = useState(() => readChartsShown(place, profileId))
  const { layouts, change } = useProcessLayouts()
  // Only the costlier numbers of the columns shown are read.
  const processes = useProcesses(profileId, running, detailsOf(layouts[tab]))
  const endings = useEnding(profileId, processes.sample)
  const pick = (next: ProcessTab) => {
    setTab(next)
    writeTab(next)
  }
  const toggleCharts = () => {
    writeChartsShown(place, profileId, !charts)
    setCharts(!charts)
  }
  return (
    <div className="flex flex-col gap-6">
      {charts ? <ProcessCharts profileId={profileId} hardware={hardware} processes={processes} /> : null}
      <ProcessMonitor tab={tab} onTab={pick} layouts={layouts} change={change}
        sample={processes.sample} error={processes.error} direct={hardware === null}
        charts={{ shown: charts, onToggle: toggleCharts }}
        onOpenWindow={place === 'panel' && !isWindowsDesktop() ? () => { api.processWindowShow(profileId).catch(showError) } : undefined}
        onEnd={endings.ask} onKill={row => endings.kill(row)} />
      <EndingDialogs endings={endings} />
    </div>
  )
}

export function ProcessesSection({ profile }: { profile: ProfileDetail }) {
  if (profile.state !== 'running') return <StoppedRow id={profile.id} />
  const direct = profile.runtimeMode === 'direct_host'
  return <ProcessesView profileId={profile.id} hardware={direct ? null : profile.hardware} running place="panel" />
}

function StoppedRow({ id }: { id: string }) {
  return (
    <Panel flush>
      <div className="flex min-h-11 items-center justify-between gap-3 px-4 text-sm text-muted-foreground">
        {t('The machine is stopped: nothing runs in it.')}
        <StartButton size="xs" variant="outline" onClick={() => { startMachineWithCheck(id).catch(showError) }} />
      </div>
    </Panel>
  )
}
