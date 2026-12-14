/* Section 2 of the Control Hub: integrated synced Projects (with collapsible
   Host build bridge for local AI Agent profiles). Shown for AI Agent and Clean
   Linux, and for Private Browser only once synced projects exist (or when
   explicitly toggled in Customize hub). */
import type { ProfileDetail } from '~/shared/api'
import { useHubLayout } from '~/shared/hub-layout-store'

import { showTerminal, typeInTerminal } from '~/features/terminal'

import { cdLine } from './project-words'
import { ProjectsSection } from './ProjectsSection'

export function ControlHubWorkSection({
  profile,
  running,
  showProjects,
  onChange,
  onOpenProviders,
  onOpenHostBuild,
  onRestart,
}: {
  profile: ProfileDetail
  running: boolean
  showProjects?: boolean
  onChange: (next: ProfileDetail) => void
  onOpenProviders?: () => void
  onOpenHostBuild?: () => void
  onRestart?: () => void
}) {
  const layout = useHubLayout(profile)
  const projectsVisible = showProjects ?? layout.projects
  if (!projectsVisible) return null
  return (
    <section data-control-hub-work className="flex flex-col gap-5">
      <ProjectsSection
        key={`projects-${profile.id}`}
        profileId={profile.id}
        running={running}
        profile={profile}
        onProfileChange={onChange}
        onOpenProviders={onOpenProviders}
        onOpenHostBuild={onOpenHostBuild}
        onRestart={onRestart}
        onTerminal={project => {
          typeInTerminal(profile.id, cdLine(project))
          showTerminal(profile.id)
        }}
      />
    </section>
  )
}
