/* The profile's projects (ADR 0006): folders on this computer kept in sync with
   `~/work/<name>` in its machine while it runs. One card, a row per project
   (docs/DESIGN.md §13); «Add project» opens the in-app directory picker right
   away. On profiles with AI agents enabled, a quiet collapsible row at
   the bottom opens the opt-in «Computer bridge» without cluttering Overview. */
import { useEffect, useState } from 'react'
import { ChevronRightIcon, FolderSyncIcon, HammerIcon, PlusIcon } from 'lucide-react'

import { api, type ProfileDetail, type ProjectView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { isAgentsEnabled } from '~/shared/profile-modes'
import { refreshProfiles } from '~/shared/profiles-store'
import { STORAGE_KEYS } from '~/shared/storage'
import { Button } from '~/shared/ui/button'
import { Collapsible, CollapsiblePanel } from '~/shared/ui/collapsible'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { showError } from '~/shared/ui/error-toast'
import { ListRowButton } from '~/shared/ui/list-row'
import { SettingsSection } from '~/shared/ui/settings/settings-layout'
import { VisibleText } from '~/shared/ui/visible-text'

import { AddProjectDialog } from './AddProjectDialog'
import { ConnectEditorDialog } from './ConnectEditorDialog'
import { ControlHubSection } from './ControlHubSection'
import { isFirstCopy, settleFirstCopies } from './first-copies'
import { hostBuildModeLabel } from './host-build-words'
import { HostBuildSection } from './HostBuildSection'
import { MachineFolderRow } from './MachineFolderRows'
import { projectsWords } from './overview-words'
import { ProjectList } from './ProjectList'
import { ProjectRow, type ProjectActions } from './ProjectRow'
import { ReviewDialog, type ReviewTarget } from './ReviewDialog'
import { SaveToComputerDialog } from './SaveToComputerDialog'
import { showsHostBuildSetting } from './sections'
import { useMachineFolders } from './useMachineFolders'
import { useProjects } from './useProjects'

function failed(e: unknown) {
  showError(e)
}

function ProjectsDialogs({
  profileId,
  profile,
  addOpen,
  connecting,
  removing,
  reviewing,
  saving,
  onCloseAdd,
  onCloseConnecting,
  onCloseRemoving,
  onCloseReviewing,
  onCloseSaving,
  onChanged,
  onSaved,
  onProfileChange,
  onOpenProviders,
}: {
  profileId: string
  profile?: ProfileDetail
  addOpen: boolean
  connecting: ProjectView | null
  removing: ProjectView | null
  reviewing: ReviewTarget | null
  saving: string | null
  onCloseAdd: () => void
  onCloseConnecting: () => void
  onCloseRemoving: () => void
  onCloseReviewing: () => void
  onCloseSaving: () => void
  onChanged: (list: ProjectView[]) => void
  onSaved: (list: ProjectView[]) => void
  onProfileChange?: (p: ProfileDetail) => void
  onOpenProviders?: () => void
}) {
  const name = removing?.name ?? ''
  return (
    <>
      <ReviewDialog profileId={profileId} target={reviewing} onClose={onCloseReviewing} />
      <AddProjectDialog profileId={profileId} open={addOpen} onClose={onCloseAdd} onAdded={onChanged} />
      <SaveToComputerDialog profileId={profileId} path={saving} onClose={onCloseSaving} onSaved={onSaved} />
      {profile ? (
        <ConnectEditorDialog
          profile={profile}
          open={connecting !== null}
          initialGuestPath={connecting?.guestPath}
          onClose={onCloseConnecting}
          onProfileChange={onProfileChange}
          onOpenProviders={onOpenProviders}
        />
      ) : null}
      <ConfirmDialog
        open={removing !== null}
        title={<VisibleText text={t('Stop syncing «{name}»?', { name })} />}
        action={t('Remove project')}
        destructive
        onClose={onCloseRemoving}
        onConfirm={() => { if (removing) api.removeProject(profileId, removing.name).then(onChanged, failed) }}
      >
        <VisibleText text={t('Nothing is deleted: the folder on this computer and ~/work/{name} in the machine stay as they are.', { name })} />
      </ConfirmDialog>
    </>
  )
}

function HostBuildTrigger({
  profile,
  open,
  onOpenHostBuild,
  onToggle,
}: {
  profile: ProfileDetail
  open: boolean
  onOpenHostBuild?: () => void
  onToggle: () => void
}) {
  return (
    <ListRowButton
      flush
      aria-expanded={onOpenHostBuild ? undefined : open}
      className="first:rounded-t-2xl last:rounded-b-2xl"
      leading={<HammerIcon aria-hidden className="size-4 shrink-0 text-muted-foreground" />}
      label={t('Computer bridge')}
      trailing={(
        <span className="inline-flex items-center gap-1.5 text-xs text-muted-foreground">
          <span>{hostBuildModeLabel(profile.hostBuildMode)}</span>
          <ChevronRightIcon aria-hidden className={cn('size-3.5 transition-transform duration-hover ease-out motion-reduce:transition-none', !onOpenHostBuild && open && 'rotate-90')} />
        </span>
      )}
      onClick={onOpenHostBuild ?? onToggle}
    />
  )
}

type ProjectsSectionProps = {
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
  /** Omits the outer section heading when rendered inside Profile Settings. */
  hideTitle?: boolean
  /** Renders as a collapsible Control Hub section with persisted collapsed state. */
  collapsible?: boolean
}

export function ProjectsSection({
  profileId, running, onTerminal, profile, onProfileChange, onOpenProviders, onOpenHostBuild,
  hideTitle = false, collapsible = false,
}: ProjectsSectionProps) {
  const { projects, state, reload, replace } = useProjects(profileId)
  const [addOpen, setAddOpen] = useState(false)
  const [connecting, setConnecting] = useState<ProjectView | null>(null)
  const [removing, setRemoving] = useState<ProjectView | null>(null)
  const [reviewing, setReviewing] = useState<ReviewTarget | null>(null)
  const [hostBuildOpen, setHostBuildOpen] = useState(false)
  const machine = useMachineFolders(profileId, running)
  const [saving, setSaving] = useState<string | null>(null)
  useEffect(() => { if (projects) settleFirstCopies(profileId, projects) }, [profileId, projects])
  // A project added or removed elsewhere (the Files view) changes what is only in the machine.
  const count = projects?.length
  const [seenCount, setSeenCount] = useState(count)
  if (count !== seenCount) {
    setSeenCount(count)
    if (seenCount !== undefined && count !== undefined) machine.reload()
  }

  const changed = (list: ProjectView[]) => {
    replace(list)
    // The overview counts the projects.
    refreshProfiles()
  }
  const saved = (list: ProjectView[]) => {
    changed(list)
    machine.reload()
  }
  const actions: ProjectActions = {
    onConnect: profile ? p => setConnecting(p) : undefined,
    onReveal: (p, file) => { api.revealProject(profileId, p.name, file).catch(failed) },
    onTerminal,
    onRemove: setRemoving,
    onFiles: p => api.projectFiles(profileId, p.name),
    onReview: (p, path) => setReviewing({ project: p.name, path }),
  }
  const showHostBuild = Boolean(showsHostBuildSetting(profile) && isAgentsEnabled(profile) && onProfileChange)
  const addButton = (
    <Button size="xs" variant="outline" onClick={() => setAddOpen(true)}>
      <PlusIcon aria-hidden />
      {t('Add project')}
    </Button>
  )
  const sectionBody = (
    <>
      <ProjectList projects={projects} state={state} reload={reload}
        row={p => <ProjectRow key={p.name} project={p} running={running} actions={actions} firstCopy={isFirstCopy(profileId, p.name)} />}
        onlyInMachine={machine.folders.map(f => <MachineFolderRow key={f.path} folder={f} onSave={g => setSaving(g.path)} />)} />
      {showHostBuild && profile ? (
        <HostBuildTrigger profile={profile} open={hostBuildOpen} onOpenHostBuild={onOpenHostBuild} onToggle={() => setHostBuildOpen(v => !v)} />
      ) : null}
    </>
  )
  const hostBuildPanel = !onOpenHostBuild && showHostBuild && profile && onProfileChange ? (
    <Collapsible open={hostBuildOpen} onOpenChange={setHostBuildOpen}>
      <CollapsiblePanel>
        <div className="pt-4">
          <HostBuildSection key={profile.id} profile={profile} onChange={onProfileChange} />
        </div>
      </CollapsiblePanel>
    </Collapsible>
  ) : null

  return (
    <>
      {collapsible && !hideTitle ? (
        <ControlHubSection
          data-control-hub-projects
          title={t('Projects')}
          storageKey={STORAGE_KEYS.profileProjectsCollapsed}
          grouped
          headerAction={addButton}
          summary={projects ? projectsWords(projects) : null}
          afterGroup={hostBuildPanel}
        >
          {sectionBody}
        </ControlHubSection>
      ) : (
        <div className="flex flex-col">
          <SettingsSection
            title={hideTitle ? undefined : t('Projects')}
            icon={hideTitle ? undefined : <FolderSyncIcon aria-hidden />}
            headerAction={addButton}
          >
            {sectionBody}
          </SettingsSection>
          {hostBuildPanel}
        </div>
      )}
      <ProjectsDialogs
        profileId={profileId} profile={profile} addOpen={addOpen} connecting={connecting}
        removing={removing} reviewing={reviewing} saving={saving}
        onCloseAdd={() => setAddOpen(false)} onCloseConnecting={() => setConnecting(null)}
        onCloseRemoving={() => setRemoving(null)} onCloseReviewing={() => setReviewing(null)}
        onCloseSaving={() => setSaving(null)} onChanged={changed} onSaved={saved}
        onProfileChange={onProfileChange} onOpenProviders={onOpenProviders}
      />
    </>
  )
}
