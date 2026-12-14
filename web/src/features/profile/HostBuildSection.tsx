/* Opt-in host build bridge card (ADR 0030) on a local profile's Overview.
   Selects between `off`, `restricted` (offline sandbox + script approval),
   and `full` (direct execution in the synced project folder on this computer). */
import { useCallback, useEffect, useRef, useState } from 'react'
import { CopyIcon, HammerIcon, RefreshCwIcon, ShieldCheckIcon } from 'lucide-react'

import {
  api,
  errorMessage,
  type HostBuildMode,
  type HostBuildProject,
  type HostBuildStatus,
  type ProfileDetail,
} from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button, IconButton, InlineButton } from '~/shared/ui/button'
import { CommandBlock } from '~/shared/ui/code'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { clipboard } from '~/shared/ui/context-menu'
import { Dot } from '~/shared/ui/dot'
import { showError } from '~/shared/ui/error-toast'
import { SettingsNote, SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { RowsSkeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { Toggle, ToggleGroup } from '~/shared/ui/toggle-group'
import { VisibleText } from '~/shared/ui/visible-text'

import { projectDotTone, shortDigest, splitChangedScripts } from './host-build-words'

const EXAMPLE_COMMAND = 'host-build cargo test'
const SKELETON_ROWS = 2
const MODES: readonly HostBuildMode[] = ['off', 'restricted', 'full']

type SettledStatus =
  | { kind: 'ready'; data: HostBuildStatus }
  | { kind: 'error'; message: string }

function useHostBuildState(profile: ProfileDetail, onChange: (p: ProfileDetail) => void) {
  const mode = profile.hostBuildMode
  const isRestricted = mode === 'restricted'
  const [toggling, setToggling] = useState(false)
  const [busyProject, setBusyProject] = useState<string | null>(null)
  const [fetching, setFetching] = useState(false)
  const [settled, setSettled] = useState<SettledStatus | null>(null)
  const [changedRunningId, setChangedRunningId] = useState<string | null>(null)
  const mountedRef = useRef(true)
  const seqRef = useRef(0)

  if (changedRunningId !== null && (profile.state !== 'running' || changedRunningId !== profile.id)) {
    setChangedRunningId(null)
  }

  useEffect(() => {
    mountedRef.current = true
    return () => {
      mountedRef.current = false
    }
  }, [])

  const applyFetched = useCallback((seq: number, result: SettledStatus) => {
    if (!mountedRef.current || seq !== seqRef.current) return
    setSettled(result)
    setFetching(false)
  }, [])

  const refresh = useCallback(() => {
    const seq = ++seqRef.current
    setFetching(true)
    api.hostBuildStatus(profile.id).then(
      data => applyFetched(seq, { kind: 'ready', data }),
      (e: unknown) => applyFetched(seq, { kind: 'error', message: errorMessage(e) }),
    )
  }, [profile.id, applyFetched])

  useEffect(() => {
    if (!isRestricted) return
    const seq = ++seqRef.current
    api.hostBuildStatus(profile.id).then(
      data => applyFetched(seq, { kind: 'ready', data }),
      (e: unknown) => applyFetched(seq, { kind: 'error', message: errorMessage(e) }),
    )
    return () => {
      seqRef.current += 1
    }
  }, [profile.id, isRestricted, applyFetched])

  useEffect(() => {
    if (!isRestricted) return
    return api.onProjects(change => {
      if (change.id === profile.id) refresh()
    })
  }, [profile.id, isRestricted, refresh])

  const setMode = (nextMode: HostBuildMode) => {
    setToggling(true)
    const wasRunning = profile.state === 'running'
    api.setHostBuildMode(profile.id, nextMode).then(
      next => {
        if (!mountedRef.current) return
        if (wasRunning && next.hostBuildMode !== mode) setChangedRunningId(profile.id)
        if (next.hostBuildMode !== 'restricted') {
          seqRef.current += 1
          setFetching(false)
          setSettled(null)
        }
        onChange(next)
      },
      (e: unknown) => {
        if (mountedRef.current) showError(e)
      },
    ).finally(() => {
      if (mountedRef.current) setToggling(false)
    })
  }

  const approve = (project: HostBuildProject) => {
    if (!project.digest) return
    const seq = ++seqRef.current
    setBusyProject(project.name)
    api.approveHostBuild(profile.id, project.name, project.digest).then(
      data => applyFetched(seq, { kind: 'ready', data }),
      (e: unknown) => {
        if (!mountedRef.current) return
        showError(e)
        refresh()
      },
    ).finally(() => {
      if (mountedRef.current) setBusyProject(null)
    })
  }

  const revoke = (project: HostBuildProject) => {
    const seq = ++seqRef.current
    setBusyProject(project.name)
    api.revokeHostBuild(profile.id, project.name).then(
      data => applyFetched(seq, { kind: 'ready', data }),
      (e: unknown) => {
        if (mountedRef.current) showError(e)
      },
    ).finally(() => {
      if (mountedRef.current) setBusyProject(null)
    })
  }

  const loading = fetching || (isRestricted && settled === null)
  const projects = settled?.kind === 'ready' ? settled.data.projects : null
  const error = settled?.kind === 'error' ? settled.message : null
  const restartPending = profile.state === 'running' && changedRunningId === profile.id
  return { mode, toggling, busyProject, loading, projects, error, restartPending, refresh, setMode, approve, revoke }
}

export function HostBuildSection({ profile, onChange, onRestart }: {
  profile: ProfileDetail
  onChange: (p: ProfileDetail) => void
  onRestart?: () => void
}) {
  const { mode, toggling, busyProject, loading, projects, error, restartPending, refresh, setMode, approve, revoke } =
    useHostBuildState(profile, onChange)
  const [confirmingFull, setConfirmingFull] = useState(false)

  const copyCommand = () => {
    void clipboard.write(EXAMPLE_COMMAND).then(
      () => showToast(t('Copied command')),
      (e: unknown) => showError(e),
    )
  }

  const selectMode = (picked: HostBuildMode) => {
    if (picked === 'full') {
      setConfirmingFull(true)
      return
    }
    setMode(picked)
  }

  return (
    <SettingsSection
      title={t('Host build bridge')}
      icon={<HammerIcon aria-hidden />}
      headerAction={mode === 'restricted' ? (
        <IconButton label={t('Refresh build scripts')} size="icon-sm" variant="outline" disabled={loading} onClick={refresh}>
          {loading ? <Spinner size="xs" /> : <RefreshCwIcon aria-hidden />}
        </IconButton>
      ) : undefined}
    >
      <SettingsRow
        icon={<ShieldCheckIcon aria-hidden />}
        title={t('Run builds on this computer')}
        description={t('Run Xcode and build tools on this computer in an offline sandbox or directly in synced projects.')}
        control={(
          <ToggleGroup
            aria-label={t('Host access mode')}
            value={[mode]}
            onValueChange={next => {
              const picked = MODES.find(m => next.includes(m) && m !== mode)
              if (picked) selectMode(picked)
            }}
          >
            <Toggle value="off" disabled={toggling}>{t('Off')}</Toggle>
            <Toggle value="restricted" disabled={toggling}>{t('Restricted')}</Toggle>
            <Toggle value="full" disabled={toggling}>{t('Full')}</Toggle>
          </ToggleGroup>
        )}
      />
      {mode === 'off' && restartPending ? (
        <SettingsNote>
          <RestartEffectNote onRestart={onRestart} />
        </SettingsNote>
      ) : null}
      {mode === 'restricted' ? (
        <>
          <UsageHint running={profile.state === 'running'} onCopy={copyCommand} onRestart={onRestart} />
          <ProjectTrustList projects={projects} error={error} busyProject={busyProject}
            onRetry={refresh} onApprove={approve} onRevoke={revoke} />
        </>
      ) : null}
      {mode === 'full' ? <FullModeNote running={profile.state === 'running'} onRestart={onRestart} /> : null}
      <ConfirmDialog
        open={confirmingFull}
        title={t('Enable full host access?')}
        action={t('Enable full access')}
        destructive
        onClose={() => setConfirmingFull(false)}
        onConfirm={() => setMode('full')}
      >
        {t('Full mode runs cargo, swift, xcodebuild, xcrun, codesign, open, npm, and pnpm directly on this computer in your synced project folder without the offline sandbox or script approval. Commands have unrestricted access to this computer’s network, filesystem, and Keychain. Only enable it on trusted profiles.')}
      </ConfirmDialog>
    </SettingsSection>
  )
}

function RestartEffectNote({ onRestart }: { onRestart?: () => void }) {
  return (
    <p className="flex flex-wrap items-center gap-x-2 text-xs text-muted-foreground">
      <span>{t('Changing this setting takes effect the next time the machine starts.')}</span>
      {onRestart ? <InlineButton onClick={onRestart}>{t('Restart now')}</InlineButton> : null}
    </p>
  )
}

function UsageHint({ running, onCopy, onRestart }: { running: boolean; onCopy: () => void; onRestart?: () => void }) {
  return (
    <SettingsNote>
      <div className="flex flex-col gap-2">
        <CommandBlock
          command={EXAMPLE_COMMAND}
          action={(
            <IconButton label={t('Copy command')} onClick={onCopy}>
              <CopyIcon aria-hidden />
            </IconButton>
          )}
        />
        {running ? <RestartEffectNote onRestart={onRestart} /> : null}
      </div>
    </SettingsNote>
  )
}

function FullModeNote({ running, onRestart }: { running: boolean; onRestart?: () => void }) {
  return (
    <SettingsNote>
      <div className="flex flex-col gap-2 text-xs text-muted-foreground">
        <p>
          {t('Transparent commands available inside the machine: xcodebuild, xcrun, swift, codesign, and open (plus cargo, npm, and pnpm via host-build). Commands run directly on this computer without the offline sandbox, with unrestricted access to this computer’s network, filesystem, and Keychain.')}
        </p>
        {running ? <RestartEffectNote onRestart={onRestart} /> : null}
      </div>
    </SettingsNote>
  )
}

function ProjectTrustList({ projects, error, busyProject, onRetry, onApprove, onRevoke }: {
  projects: HostBuildProject[] | null
  error: string | null
  busyProject: string | null
  onRetry: () => void
  onApprove: (project: HostBuildProject) => void
  onRevoke: (project: HostBuildProject) => void
}) {
  if (projects) {
    if (projects.length === 0) {
      return (
        <div className="px-4 py-3 text-sm text-muted-foreground">
          {t('Attach a project above to run sandboxed host builds.')}
        </div>
      )
    }
    return (
      <>
        {projects.map(project => (
          <ProjectTrustRow
            key={project.name}
            project={project}
            busy={busyProject === project.name}
            onApprove={() => onApprove(project)}
            onRevoke={() => onRevoke(project)}
          />
        ))}
      </>
    )
  }
  if (error) {
    return (
      <div className="flex items-center gap-3 px-4 py-3 text-xs">
        <span className="text-muted-foreground">{error}</span>
        <InlineButton tone="muted" onClick={onRetry}>
          {t('Retry')}
        </InlineButton>
      </div>
    )
  }
  return (
    <div className="px-4 py-2">
      <RowsSkeleton rows={SKELETON_ROWS} label={t('Loading build script status')} />
    </div>
  )
}

function ProjectTrustRow({ project, busy, onApprove, onRevoke }: {
  project: HostBuildProject
  busy: boolean
  onApprove: () => void
  onRevoke: () => void
}) {
  const { shown, remaining } = splitChangedScripts(project.changedScripts)
  return (
    <div className="flex flex-wrap items-center justify-between gap-3 px-4 py-3" data-host-build-project={project.name}>
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        <div className="flex min-w-0 flex-wrap items-center gap-2 text-xs">
          <span className="truncate font-mono text-sm font-medium text-foreground">
            <VisibleText text={project.name} />
          </span>
          <Dot tone={projectDotTone(project.state)} aria-hidden />
          <ProjectTrustSummary project={project} />
        </div>
        {project.state === 'needsApproval' && shown.length > 0 ? (
          <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs text-muted-foreground">
            {shown.map(script => (
              <span key={script} className="font-mono text-foreground/80">
                <VisibleText text={script} />
              </span>
            ))}
            {remaining > 0 ? (
              <span>{t('+{n} more', { n: remaining })}</span>
            ) : null}
          </div>
        ) : null}
      </div>
      <div className="flex shrink-0 items-center gap-2">
        {project.state === 'approved' ? (
          <Button size="xs" variant="outline" disabled={busy} onClick={onRevoke}>
            {busy ? <Spinner size="xs" /> : null}
            {t('Revoke')}
          </Button>
        ) : project.state === 'needsApproval' && project.digest ? (
          <Button size="xs" variant="default" disabled={busy} onClick={onApprove}>
            {busy ? <Spinner size="xs" /> : null}
            {t('Approve')}
          </Button>
        ) : null}
      </div>
    </div>
  )
}

function ProjectTrustSummary({ project }: { project: HostBuildProject }) {
  switch (project.state) {
    case 'none':
      return <span className="text-muted-foreground">{t('No build scripts')}</span>
    case 'approved':
      return (
        <span className="flex items-center gap-1.5 text-muted-foreground">
          <span>{t('Approved')}</span>
          {project.digest ? (
            <span className="font-mono text-foreground/80">{shortDigest(project.digest)}</span>
          ) : null}
        </span>
      )
    case 'needsApproval':
      return <span className="text-warning-foreground">{t('Approval required')}</span>
    case 'unreadable':
      return <span className="text-destructive-foreground">{t('Folder unreadable')}</span>
  }
}
