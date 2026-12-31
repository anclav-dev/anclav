/* A profile's events in words (ADR 0026): one short sentence per event from
   its kind and facts, whether it reports a problem (its icon then turns
   yellow or red, docs/DESIGN.md §6), and its time — the clock today, «yesterday»
   and the clock, else the date. */
import type { ExitKind, MachineEventRow, ToolRunResult } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { exitDownWords } from '~/shared/network-words'
import { EXIT_KINDS, exitLabel } from '~/shared/profile-words'
import { clockText, dayText } from '~/shared/format'

import { runResultWords } from './computer-tools-words'
import { hostBuildModeLabel } from './host-build-words'

export type EventTone = 'plain' | 'warning' | 'destructive'

const DAY_MS = 86_400_000

function count(e: MachineEventRow, name: string): number {
  return Number(e.facts?.[name] ?? 0)
}

function fact(e: MachineEventRow, name: string): string {
  return e.facts?.[name] ?? ''
}

function started(by: string): string {
  switch (by) {
    case 'ssh': return t('SSH connection started the machine')
    case 'cli': return t('Machine started from the command line')
    default: return t('Machine started')
  }
}

function stopped(e: MachineEventRow): string {
  switch (fact(e, 'by')) {
    case 'idle': return t('Machine stopped: nothing in it was used for a while')
    case 'low_battery': {
      const percent = fact(e, 'percent')
      return percent
        ? t('Machine stopped due to low battery ({percent}%)', { percent })
        : t('Machine stopped due to low battery')
    }
    case 'crash': return t('Machine stopped after a crash')
    case 'outside': return t('Machine stopped from the command line or from inside')
    default: return t('Machine stopped')
  }
}

function exitChanged(e: MachineEventRow): string {
  const raw = fact(e, 'exit')
  const exit = EXIT_KINDS.includes(raw as ExitKind) ? exitLabel(raw as ExitKind) : raw
  return fact(e, 'later')
    ? t('Exit changed to {exit}: applies after a restart', { exit })
    : t('Exit changed to {exit}', { exit })
}

function hostBuildChanged(e: MachineEventRow): string {
  const raw = fact(e, 'mode')
  const mode = hostBuildModeLabel(raw === 'full' || raw === 'restricted' ? raw : 'off')
  return t('Computer bridge changed to {mode}', { mode })
}

function reach(e: MachineEventRow): string {
  switch (fact(e, 'result')) {
    case 'all': return t('Every site the agents need opens through the exit')
    case 'none': return t('No site the agents need opens through the exit')
    default: return tn(count(e, 'blocked'), {
      one: '{n} site the agents need does not open through the exit',
      other: '{n} sites the agents need do not open through the exit',
    })
  }
}

function browserFailed(e: MachineEventRow): string {
  switch (fact(e, 'why')) {
    case 'timed_out': return t('The browser did not start in time')
    case 'not_installed': return t('The browser is not in this machine')
    default: return t('The browser did not start')
  }
}

function harness(e: MachineEventRow): string {
  const vars = { harness: fact(e, 'harness'), version: fact(e, 'version') }
  switch (e.kind) {
    case 'harness_installed': return t('{harness} {version} installed', vars)
    case 'harness_updated': return t('{harness} updated to {version}', vars)
    case 'harness_removed': return t('{harness} removed', vars)
    default: return t('{harness} could not be installed or updated', vars)
  }
}

function project(e: MachineEventRow): string {
  const vars = { project: fact(e, 'project') }
  return e.kind === 'sync_conflict'
    ? tn(count(e, 'count'), {
      one: '{project}: {n} file changed on both sides',
      other: '{project}: {n} files changed on both sides',
    }, vars)
    : tn(count(e, 'count'), {
      one: '{project}: {n} file waits for your review',
      other: '{project}: {n} files wait for your review',
    }, vars)
}

function privacy(e: MachineEventRow): string {
  const found = count(e, 'findings')
  return found === 0
    ? t('Privacy check: nothing of this computer shows')
    : tn(found, { one: 'Privacy check: {n} thing of this computer shows', other: 'Privacy check: {n} things of this computer show' })
}

const TOOL_RUN_RESULTS: readonly ToolRunResult[] = ['succeeded', 'failed', 'denied', 'stopped', 'timedOut']

function toolRan(e: MachineEventRow): string {
  const tool = fact(e, 'tool')
  const projectName = fact(e, 'project')
  const raw = fact(e, 'result')
  const result = TOOL_RUN_RESULTS.includes(raw as ToolRunResult) ? runResultWords(raw as ToolRunResult) : raw
  return projectName
    ? t('{tool} in {project}: {result}', { tool, project: projectName, result })
    : t('{tool}: {result}', { tool, result })
}

/** The event as one sentence. */
export function eventWords(e: MachineEventRow): string {
  switch (e.kind) {
    case 'started': return started(fact(e, 'by'))
    case 'stopped': return stopped(e)
    case 'restarted': return t('Machine restarted')
    case 'start_failed': return t('Machine did not start')
    case 'failed': return t('The machine reported a problem')
    case 'image_older': return t('Runs on an older image: a restart brings the new one')
    case 'image_updated': return t('Now runs on the current image')
    case 'exit_changed': return exitChanged(e)
    case 'exit_down': return exitDownWords(fact(e, 'why'))
    case 'exit_back': return t('The exit connects again')
    case 'reach_changed': return reach(e)
    case 'browser_installed': return t('Browser installed')
    case 'browser_removed': return t('Browser removed')
    case 'browser_opened': return t('Browser opened')
    case 'browser_failed': return browserFailed(e)
    case 'harness_installed':
    case 'harness_updated':
    case 'harness_removed':
    case 'harness_failed': return harness(e)
    case 'signed_in': return t('Signed in to {harness}', { harness: fact(e, 'harness') })
    case 'signed_out': return t('Signed out of {harness}', { harness: fact(e, 'harness') })
    case 'sync_conflict':
    case 'review_waiting': return project(e)
    case 'memory_returned': return (e.count ?? 1) > 1
      ? tn(e.count ?? 1, { one: 'Gave memory back to the computer {n} time', other: 'Gave memory back to the computer {n} times' })
      : t('Gave memory back to the computer')
    case 'privacy_checked': return privacy(e)
    case 'host_build_changed': return hostBuildChanged(e)
    case 'profile_exported': return fact(e, 'disk') === 'yes'
      ? t('Profile exported with disk')
      : fact(e, 'user_data') === 'yes'
        ? t('Profile exported with user data')
        : t('Profile exported')
    case 'profile_imported': return fact(e, 'disk') === 'yes'
      ? t('Profile imported with disk')
      : fact(e, 'user_data') === 'yes'
        ? t('Profile imported with user data')
        : t('Profile imported')
    case 'tool_ran': return toolRan(e)
  }
}

/** Whether the event reports a problem, and how bad. */
export function eventTone(e: MachineEventRow): EventTone {
  switch (e.kind) {
    case 'start_failed':
    case 'failed':
    case 'browser_failed':
    case 'harness_failed': return 'destructive'
    case 'stopped': {
      const by = fact(e, 'by')
      if (by === 'crash') return 'destructive'
      if (by === 'low_battery') return 'warning'
      return 'plain'
    }
    case 'exit_down':
    case 'image_older':
    case 'sync_conflict':
    case 'review_waiting': return 'warning'
    case 'reach_changed': return fact(e, 'result') === 'all' ? 'plain' : 'warning'
    case 'privacy_checked': return count(e, 'findings') > 0 ? 'warning' : 'plain'
    case 'host_build_changed': return fact(e, 'mode') === 'full' ? 'warning' : 'plain'
    case 'tool_ran': {
      const result = fact(e, 'result')
      if (result === 'failed') return 'destructive'
      if (result === 'timedOut' || result === 'denied') return 'warning'
      return 'plain'
    }
    default: return 'plain'
  }
}

/** When: the clock today, «yesterday» and the clock, else the date and the clock. */
export function eventTime(at: number, now: Date): string {
  const when = at * 1000
  const midnight = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime()
  if (when >= midnight) return clockText(when)
  if (when >= midnight - DAY_MS) return t('yesterday {time}', { time: clockText(when) })
  return dayText(when, { clock: true })
}
