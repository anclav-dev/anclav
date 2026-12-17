/* A terminal tab of a profile's work area: its shell, which opens once the
   machine runs (started from here when it is off). The profile's state comes
   from the shared list, so the tab follows a start or stop made anywhere. */
import { Suspense } from 'react'

import { TerminalPane } from '~/features/terminal'
import { startMachineWithCheck } from '~/shared/start-resources'
import { useProfileState } from '~/shared/profiles-store'
import { showError } from '~/shared/ui/error-toast'
import { PaneFrame, type PaneControls } from '~/shared/ui/pane-frame'
import { TerminalLinesSkeleton } from '~/shared/ui/surface-skeletons'

import { openInTerminal } from './connect'

export function TerminalPage({ profileId, slot, title, controls }: {
  profileId: string
  slot: number
  title: string
  controls: PaneControls
}) {
  const state = useProfileState(profileId)
  const loading = (
    <PaneFrame title={title} controls={controls}>
      <TerminalLinesSkeleton lines={5} className="min-h-0 flex-1" />
    </PaneFrame>
  )
  if (state === undefined) return loading
  return (
    <Suspense fallback={loading}>
      <TerminalPane profileId={profileId} slot={slot} title={title} running={state === 'running'} controls={controls}
        onStart={() => { startMachineWithCheck(profileId).catch(showError) }}
        onOpenOutside={() => openInTerminal(profileId)} />
    </Suspense>
  )
}
