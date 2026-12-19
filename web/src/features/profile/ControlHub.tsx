/* Control Hub main canvas for an active profile (T3/OpenCode Carbon):
   1. Active alerts only (`ProfileHeader` with `alertsOnly` — zero noise when healthy)
   2. Collapsible 3-card resource strip (`CPU`, `RAM`, `Disk`)
   3. Configurable work blocks (`Browser`, `Projects`)
   4. Connected optional modules 1-line hairline list + «+ Manage modules». */
import type { ProfileDetail } from '~/shared/api'
import { useHubLayout } from '~/shared/hub-layout-store'

import { ControlHubBrowserSection } from './ControlHubBrowserSection'
import { ControlHubModules } from './ControlHubModules'
import { ControlHubStatusGrid } from './ControlHubStatusGrid'
import { ControlHubWorkSection } from './ControlHubWorkSection'
import { ProfileHeader } from './ProfileHeader'
import type { ProfileView } from './profile-view'
import type { useEndingGuard } from './useEndingGuard'
import type { useMachine } from './useMachine'

export function ControlHub({
  profile,
  machine,
  guard,
  visible = true,
  hiddenFromAssistive = false,
  onChange,
  onOpen,
  onOpenNetwork,
  onOpenProviders,
  onRestart,
  onOpenTransfer,
  onOpenExtensionSettings,
}: {
  profile: ProfileDetail
  machine: ReturnType<typeof useMachine>
  guard: ReturnType<typeof useEndingGuard>
  /** False while covered by Files/Browser, maximized terminal, or full-screen settings. */
  visible?: boolean
  /** True while Profile Settings (drawer or full-screen) covers Control Hub. */
  hiddenFromAssistive?: boolean
  onChange: (next: ProfileDetail) => void
  onOpen: (view: ProfileView) => void
  onOpenNetwork: () => void
  onOpenProviders?: () => void
  onRestart: () => void
  onOpenTransfer?: (transferId: string, profileId?: string | null) => void
  onOpenExtensionSettings?: () => void
}) {
  const running = machine.view.shown === 'running'
  const layout = useHubLayout(profile)
  return (
    <div
      data-control-hub
      aria-hidden={hiddenFromAssistive || undefined}
      inert={hiddenFromAssistive || undefined}
      className="min-h-0 flex-1 overflow-y-auto overscroll-contain [scrollbar-gutter:stable]"
    >
      <div className="mx-auto flex w-full max-w-5xl flex-col gap-6 px-8 py-6 narrow:px-4 animate-fade-in motion-reduce:animate-none">
        <ProfileHeader
          alertsOnly
          profile={profile}
          machine={machine}
          guard={guard}
          onChange={onChange}
          onNetwork={onOpenNetwork}
        />
        <ControlHubStatusGrid
          profile={profile}
          running={running}
          visible={visible}
          onOpen={onOpen}
        />
        {layout.isolatedBrowser ? (
          <ControlHubBrowserSection
            profile={profile}
            running={running}
            onChange={onChange}
            onOpen={onOpen}
            onStart={machine.act}
            onRestart={onRestart}
            onOpenTransfer={onOpenTransfer}
            onOpenExtensionSettings={onOpenExtensionSettings}
          />
        ) : null}
        <ControlHubWorkSection
          profile={profile}
          running={running}
          showProjects={layout.projects}
          onChange={onChange}
          onOpenProviders={onOpenProviders}
          onOpenHostBuild={() => onOpen('host-build')}
        />
        {layout.connectedModules ? (
          <ControlHubModules
            profile={profile}
            running={running}
            onOpen={onOpen}
          />
        ) : null}
      </div>
    </div>
  )
}
