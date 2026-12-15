/* The profile's projects (ADR 0006): folders on this computer kept in sync with
   `~/work/<name>` in its machine while it runs. One card, a row per project
   (docs/DESIGN.md §13); «Add project» opens the in-app directory picker right
   away. On local profiles with AI agents enabled, a quiet collapsible row at
   the bottom opens the opt-in Host build bridge without cluttering Overview. */
import { useState, type ReactNode } from 'react'
import { ChevronRightIcon, FolderSyncIcon, HammerIcon, PlusIcon } from 'lucide-react'

import { api, type HostBuildMode, type ProfileDetail, type ProjectView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import type { Load } from '~/shared/lib/use-load'
import { isAgentsEnabled } from '~/shared/profile-modes'
import { refreshProfiles } from '~/shared/profiles-store'
import { Button, InlineButton } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { showError } from '~/shared/ui/error-toast'
import { ListRowButton } from '~/shared/ui/list-row'
import { SettingsSection } from '~/shared/ui/settings/settings-layout'
import { RowsSkeleton } from '~/shared/ui/skeleton'
import { VisibleText } from '~/shared/ui/visible-text'

import { AddProjectDialog } from './AddProjectDialog'
import { ConnectEditorDialog } from './ConnectEditorDialog'
import { HostBuildSection } from './HostBuildSection'
import { ProjectRow, type ProjectActions } from './ProjectRow'
import { ReviewDialog, type ReviewTarget } from './ReviewDialog'
import { useProjects } from './useProjects'

/** Rows the skeleton shows: about what a profile keeps. */
const SKELETON_ROWS = 2

function failed(e: unknown) {
  showError(e)
}

function hostBuildModeLabel(mode: HostBuildMode): string {
  if (mode === 'full') return t('Full')
  if (mode === 'restricted') return t('Restricted')
  return t('Off')
}

export function ProjectsSection({
  profileId, running, onTerminal, profile, onProfileChange, onOpenProviders, onOpenHostBuild, onRestart, hideTitle = false,
}: {
  profileId: string
  running: boolean
  /** Opens the profile's terminal in this project's folder. */
  onTerminal: (p: ProjectView) => void
  /** When passed, adds «Open in…» to each project row to connect an external app. */
  profile?: ProfileDetail
  onProfileChange?: (p: ProfileDetail) => void
  onOpenProviders?: () => void
  /** Opens Host build directly in Profile Settings instead of expanding inline. */
  onOpenHostBuild?: () => void
  onRestart?: () => void
  /** Omits the outer section heading when rendered inside Profile Settings. */
  hideTitle?: boolean
}) {
  const { projects, state, reload, replace } = useProjects(profileId)
  const [addOpen, setAddOpen] = useState(false)
  const [connecting, setConnecting] = useState<ProjectView | null>(null)
  const [removing, setRemoving] = useState<ProjectView | null>(null)
  const [reviewing, setReviewing] = useState<ReviewTarget | null>(null)
  const [hostBuildOpen, setHostBuildOpen] = useState(false)

  const changed = (list: ProjectView[]) => {
    replace(list)
    // The overview counts the projects.
    refreshProfiles()
  }
  const actions: ProjectActions = {
    onConnect: profile ? p => setConnecting(p) : undefined,
    onReveal: (p, file) => { api.revealProject(profileId, p.name, file).catch(failed) },
    onTerminal,
    onRemove: setRemoving,
    onFiles: p => api.projectFiles(profileId, p.name),
    onReview: (p, path) => setReviewing({ project: p.name, path }),
  }
  const name = removing?.name ?? ''
  const showHostBuild = Boolean(profile && profile.location === 'local' && isAgentsEnabled(profile) && onProfileChange)

  return (
    <>
      <div className="flex flex-col gap-4">
        <SettingsSection
          title={hideTitle ? undefined : t('Projects')}
          icon={hideTitle ? undefined : <FolderSyncIcon aria-hidden />}
          headerAction={
            <Button size="xs" variant="outline" onClick={() => setAddOpen(true)}>
              <PlusIcon aria-hidden />
              {t('Add project')}
            </Button>
          }
        >
          <ProjectList projects={projects} state={state} reload={reload}
            row={p => <ProjectRow key={p.name} project={p} running={running} actions={actions} />} />
          {showHostBuild && profile ? (
            <ListRowButton
              flush
              aria-expanded={onOpenHostBuild ? undefined : hostBuildOpen}
              className="first:rounded-t-2xl last:rounded-b-2xl"
              leading={<HammerIcon aria-hidden className="size-4 shrink-0 text-muted-foreground" />}
              label={t('Host build bridge')}
              trailing={(
                <span className="inline-flex items-center gap-1.5 text-xs text-muted-foreground">
                  <span>{hostBuildModeLabel(profile.hostBuildMode)}</span>
                  <ChevronRightIcon aria-hidden className={cn('size-3.5 transition-transform duration-hover', !onOpenHostBuild && hostBuildOpen && 'rotate-90')} />
                </span>
              )}
              onClick={onOpenHostBuild ?? (() => setHostBuildOpen(v => !v))}
            />
          ) : null}
        </SettingsSection>
        {!onOpenHostBuild && showHostBuild && hostBuildOpen && profile && onProfileChange ? (
          <HostBuildSection key={profile.id} profile={profile} onChange={onProfileChange} onRestart={onRestart} />
        ) : null}
      </div>
      <ReviewDialog profileId={profileId} target={reviewing} onClose={() => setReviewing(null)} />
      <AddProjectDialog profileId={profileId} open={addOpen} onClose={() => setAddOpen(false)} onAdded={changed} />
      {profile ? (
        <ConnectEditorDialog
          profile={profile}
          open={connecting !== null}
          initialGuestPath={connecting?.guestPath}
          onClose={() => setConnecting(null)}
          onProfileChange={onProfileChange}
          onOpenProviders={onOpenProviders}
        />
      ) : null}
      <ConfirmDialog open={removing !== null} title={<VisibleText text={t('Stop syncing «{name}»?', { name })} />} action={t('Remove project')}
        destructive onClose={() => setRemoving(null)}
        onConfirm={() => { if (removing) api.removeProject(profileId, removing.name).then(changed, failed) }}>
        <VisibleText text={t('Nothing is deleted: the folder on this computer and ~/work/{name} in the machine stay as they are.', { name })} />
      </ConfirmDialog>
    </>
  )
}

/** The card's rows: a skeleton while the core answers, the reason and «Retry»
 *  when it fails, one quiet row when there are none. */
function ProjectList({ projects, state, reload, row }: {
  projects: ProjectView[] | null
  state: Load<ProjectView[]>
  reload: () => void
  row: (p: ProjectView) => ReactNode
}) {
  if (projects) {
    if (projects.length > 0) return <>{projects.map(row)}</>
    return <div className="px-4 py-3 text-sm text-muted-foreground">{t('No projects yet.')}</div>
  }
  if (state.status === 'error') {
    return (
      <div className="flex items-center gap-3 px-4 py-3 text-xs">
        <span className="text-muted-foreground"><VisibleText text={state.message} /></span>
        <InlineButton tone="muted" onClick={reload}>
          {t('Retry')}
        </InlineButton>
      </div>
    )
  }
  return (
    <div className="px-4 py-2">
      <RowsSkeleton rows={SKELETON_ROWS} label={t('Loading projects')} />
    </div>
  )
}
