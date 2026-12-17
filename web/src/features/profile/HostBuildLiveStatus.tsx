/* The live part of «Computer bridge» (`HostBuildSection`):
   the last build, and in Safe mode the projects whose build scripts wait for
   the person's «yes» (with «Allow» right there) or were allowed earlier. */
import { HistoryIcon } from 'lucide-react'

import type { HostBuildLast, HostBuildMode, HostBuildProject } from '~/shared/api'
import { t } from '~/shared/i18n'
import { agoWords } from '~/shared/profile-words'
import { Button, InlineButton } from '~/shared/ui/button'
import { Dot } from '~/shared/ui/dot'
import { FullText, Hint } from '~/shared/ui/hint'
import { SettingsNote, SettingsRow } from '~/shared/ui/settings/settings-layout'
import { SettingsRowsSkeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

import {
  buildResultTip, buildResultTone, buildResultWords, projectDotTone, projectRows, projectStateTip, splitChangedScripts,
} from './host-build-words'

export function HostBuildLiveStatus({
  mode, hasProjects, projects, lastBuild, error, now, busyProject, onRetry, onApprove, onRevoke, onOpenProjects,
}: {
  mode: Exclude<HostBuildMode, 'off'>
  /** The profile has projects that sync with this computer. */
  hasProjects: boolean
  /** Safe mode's scanned projects; `null` while loading. */
  projects: HostBuildProject[] | null
  /** `undefined` while loading. */
  lastBuild: HostBuildLast | null | undefined
  error: string | null
  now: number
  busyProject: string | null
  onRetry: () => void
  onApprove: (project: HostBuildProject) => void
  onRevoke: (project: HostBuildProject) => void
  /** Opens the profile's Projects; absent when already shown inside them. */
  onOpenProjects?: () => void
}) {
  if (!hasProjects) {
    return (
      <SettingsNote>
        <p className="flex flex-wrap items-center gap-x-2">
          <span>{t('Works for projects that sync with this computer')}</span>
          {onOpenProjects ? <InlineButton onClick={onOpenProjects}>{t('Go to projects')}</InlineButton> : null}
        </p>
      </SettingsNote>
    )
  }
  const loaded = lastBuild !== undefined && (mode !== 'restricted' || projects !== null)
  if (!loaded) {
    if (error) {
      return (
        <SettingsNote>
          <p className="flex flex-wrap items-center gap-x-3">
            <span>{error}</span>
            <InlineButton tone="muted" onClick={onRetry}>{t('Retry')}</InlineButton>
          </p>
        </SettingsNote>
      )
    }
    return (
      <SettingsRowsSkeleton rows={mode === 'restricted' ? 2 : 1} description control="button" label={t('Loading build status')} />
    )
  }
  return (
    <>
      <LastBuildRow lastBuild={lastBuild} now={now} />
      {mode === 'restricted' && projects ? projectRows(projects).map(project => (
        <ProjectRow
          key={project.name}
          project={project}
          busy={busyProject === project.name}
          onApprove={() => onApprove(project)}
          onRevoke={() => onRevoke(project)}
        />
      )) : null}
    </>
  )
}

function LastBuildRow({ lastBuild, now }: { lastBuild: HostBuildLast | null; now: number }) {
  return (
    <SettingsRow
      icon={<HistoryIcon aria-hidden />}
      title={t('Last build')}
      status={lastBuild ? (
        <span className="flex min-w-0 flex-wrap items-center gap-x-1.5" data-host-build-last={lastBuild.result}>
          <FullText text={lastBuild.project} className="font-mono text-foreground" />
          <span aria-hidden>·</span>
          <span className="tabular-nums">{agoWords(lastBuild.finishedAt, now)}</span>
          <span aria-hidden>·</span>
          <Hint text={buildResultTip(lastBuild.result)}>
            <span className="inline-flex items-center gap-1.5">
              <Dot tone={buildResultTone(lastBuild.result)} aria-hidden />
              {buildResultWords(lastBuild.result)}
            </span>
          </Hint>
        </span>
      ) : t('No builds yet')}
    />
  )
}

function ProjectRow({ project, busy, onApprove, onRevoke }: {
  project: HostBuildProject
  busy: boolean
  onApprove: () => void
  onRevoke: () => void
}) {
  const waiting = project.state === 'needsApproval'
  const { shown, remaining } = splitChangedScripts(project.changedScripts)
  return (
    <div className="flex flex-wrap items-center justify-between gap-3 px-4 py-3" data-host-build-project={project.name}>
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        <div className="flex min-w-0 flex-wrap items-center gap-2 text-xs">
          <Dot tone={projectDotTone(project.state)} aria-hidden />
          <FullText text={project.name} className="font-mono text-sm font-medium text-foreground" />
          <ProjectSummary state={project.state} />
        </div>
        {waiting && shown.length > 0 ? (
          <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs text-muted-foreground">
            {shown.map(script => (
              <span key={script} className="font-mono text-foreground/80">
                <VisibleText text={script} />
              </span>
            ))}
            {remaining > 0 ? (
              <Hint text={<VisibleText text={project.changedScripts.slice(shown.length).join(', ')} />}>
                <span>{t('+{n} more', { n: remaining })}</span>
              </Hint>
            ) : null}
          </div>
        ) : null}
      </div>
      {waiting ? (
        <Hint text={t('Let these build scripts run until they change again')}>
          <Button size="xs" variant="default" disabled={busy} onClick={onApprove}>
            {busy ? <Spinner size="xs" /> : null}
            {t('Allow')}
          </Button>
        </Hint>
      ) : project.state === 'approved' ? (
        <Hint text={t('Ask you again before its build scripts run')}>
          <InlineButton tone="muted" disabled={busy} onClick={onRevoke}>
            {t('Revoke')}
          </InlineButton>
        </Hint>
      ) : null}
    </div>
  )
}

function ProjectSummary({ state }: { state: HostBuildProject['state'] }) {
  const words = summaryOf(state)
  return words ? <Hint text={projectStateTip(state)}>{words}</Hint> : null
}

function summaryOf(state: HostBuildProject['state']) {
  switch (state) {
    case 'needsApproval': return <span className="text-warning-foreground">{t('Build scripts changed')}</span>
    case 'approved': return <span className="text-muted-foreground">{t('Allowed')}</span>
    case 'unreadable': return <span className="text-destructive-foreground">{t('Folder unreadable')}</span>
    case 'none': return null
  }
}
