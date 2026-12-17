/* Pure words and decisions for `HostBuildSection` (building Mac apps on this
   computer, ADR 0030). */
import type { HostBuildLast, HostBuildMode, HostBuildProject, HostBuildResult } from '~/shared/api'
import { t } from '~/shared/i18n'
import type { DotTone } from '~/shared/ui/dot'

const MAX_SHOWN_SCRIPTS = 3

/** The mode's name on the switch, in the projects list and in the events. */
export function hostBuildModeLabel(mode: HostBuildMode): string {
  switch (mode) {
    case 'off': return t('Off')
    case 'restricted': return t('Safe')
    case 'full': return t('Unrestricted')
  }
}

/** One short line under the switch: what the selected mode means. */
export function hostBuildModeHint(mode: HostBuildMode): string {
  switch (mode) {
    case 'off': return t('The machine runs nothing on this computer')
    case 'restricted': return t('Offline, sees only a copy of the project')
    case 'full': return t('As you, with your files and internet')
  }
}

/** What choosing the mode does, as its hover hint on the switch. */
export function hostBuildModeTip(mode: HostBuildMode): string {
  switch (mode) {
    case 'off': return t('The machine cannot run anything on this computer')
    case 'restricted': return t('A copy of the project, no internet; new build scripts wait for you')
    case 'full': return t('Right in the project folder, as you; asks you to confirm first')
  }
}

/** What to do about how the last build ended, as its hover hint. */
export function buildResultTip(result: HostBuildResult): string {
  switch (result) {
    case 'succeeded': return t('The result is back in the machine')
    case 'failed': return t('It ran and ended with an error; its output went back to the machine')
    case 'needsApproval': return t('Allow the project’s build scripts below, then build again')
    case 'refused': return t('It did not start: an unknown project, a rule said no, or a build was running')
    case 'olderImage': return t('Download the newer system in Settings, then restart this machine')
  }
}

/** What a project's state means, as its hover hint. */
export function projectStateTip(state: HostBuildProject['state']): string {
  switch (state) {
    case 'needsApproval': return t('New or changed since you allowed them; they run only once you allow')
    case 'approved': return t('Its build scripts run until they change')
    case 'unreadable': return t('This computer cannot read the project’s folder')
    case 'none': return ''
  }
}

/** How the last build ended, in plain words. */
export function buildResultWords(result: HostBuildResult): string {
  switch (result) {
    case 'succeeded': return t('Done')
    case 'failed': return t('Failed')
    case 'needsApproval': return t('Waiting for your «yes»')
    case 'refused': return t('Not started')
    case 'olderImage': return t('The machine’s image is too old for this: update it')
  }
}

export function buildResultTone(result: HostBuildResult): DotTone {
  switch (result) {
    case 'succeeded': return 'ok'
    case 'failed': return 'broken'
    case 'needsApproval': return 'attention'
    case 'refused': return 'off'
    case 'olderImage': return 'attention'
  }
}

export function projectDotTone(state: HostBuildProject['state']): DotTone {
  switch (state) {
    case 'approved': return 'ok'
    case 'needsApproval': return 'attention'
    case 'unreadable': return 'broken'
    case 'none': return 'off'
  }
}

export function splitChangedScripts(scripts: string[]): { shown: string[]; remaining: number } {
  const shown = scripts.slice(0, MAX_SHOWN_SCRIPTS)
  return { shown, remaining: Math.max(0, scripts.length - shown.length) }
}

const ROW_ORDER: Record<HostBuildProject['state'], number> = {
  needsApproval: 0,
  unreadable: 1,
  approved: 2,
  none: 3,
}

/** The projects that get a row: those waiting for a «yes» first, then the ones
 *  whose folder cannot be read, then earlier approvals (to take back). A project
 *  without build scripts has nothing to approve and gets no row. */
export function projectRows(projects: readonly HostBuildProject[]): HostBuildProject[] {
  return projects
    .filter(p => p.state !== 'none' && (p.state !== 'needsApproval' || Boolean(p.digest)))
    .sort((a, b) => ROW_ORDER[a.state] - ROW_ORDER[b.state])
}

function sameBuild(a: HostBuildLast, b: HostBuildLast): boolean {
  return a.project === b.project && a.finishedAt === b.finishedAt && a.result === b.result
}

/** The last build to show when an answer arrives: never goes back in time (a
 *  slow answer after a quicker one) and keeps what was known when the record
 *  cannot be read. `undefined` is «not loaded yet». */
export function newerLastBuild(
  prev: HostBuildLast | null | undefined,
  next: HostBuildLast | null,
): HostBuildLast | null {
  if (!next) return prev ?? null
  if (prev && (prev.finishedAt > next.finishedAt || sameBuild(prev, next))) return prev
  return next
}

/** True when a polled build has just stopped to wait for a «yes»: the project
 *  list (the heavier scan) is fetched again so its «Allow» shows up. */
export function needsRescan(prev: HostBuildLast | null | undefined, next: HostBuildLast | null): boolean {
  if (!next || next.result !== 'needsApproval') return false
  return !prev || !sameBuild(prev, next)
}
