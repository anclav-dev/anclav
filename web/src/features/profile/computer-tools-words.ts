/* Pure words and decisions for the computer's tools (ADR 0038): the sets'
   names, what a kind is, how a run is allowed and which ways are open here,
   a set's summary, a run's end. */
import type {
  ComputerTool, HostBuildMode, ToolCage, ToolGrant, ToolKind, ToolRun, ToolRunResult, ToolSet, ToolSetId,
} from '~/shared/api'
import { t } from '~/shared/i18n'
import type { DotTone } from '~/shared/ui/dot'

export function toolSetName(id: ToolSetId): string {
  switch (id) {
    case 'apple': return t('Development for Apple')
    case 'rust': return 'Rust'
    case 'python': return 'Python'
    case 'node': return 'Node.js'
    case 'go': return 'Go'
    case 'java': return 'Java'
    case 'blender': return 'Blender'
    case 'common': return t('Common tools')
    case 'custom': return t('Your own')
  }
}

export function toolKindWord(kind: ToolKind): string {
  switch (kind) {
    case 'program': return t('Program')
    case 'library': return t('Library')
    case 'sdk': return t('SDK')
    case 'manager': return t('Version manager')
  }
}

export function toolGrantWord(grant: ToolGrant): string {
  switch (grant) {
    case 'ask': return t('Ask every time')
    case 'session': return t('For this session')
    case 'always': return t('Always')
  }
}

export function toolGrantHint(grant: ToolGrant): string {
  switch (grant) {
    case 'ask': return t('Ask before every run')
    case 'session': return t('Allow without asking until the machine stops')
    case 'always': return t('Allow permanently for this profile (re-asks if build files change)')
  }
}

/** The ways a run may be allowed here: everything inside a cage; without one
 *  (Unrestricted) never «always»; with no cage on this computer only asking. */
export function allowedGrants(mode: HostBuildMode, cage: ToolCage): readonly ToolGrant[] {
  if (mode === 'full') return ['ask', 'session']
  if (cage === 'none') return ['ask']
  return ['ask', 'session', 'always']
}

/** Why some ways are closed here (the list's note under them). */
export function closedGrantsWhy(mode: HostBuildMode, cage: ToolCage): string {
  if (mode === 'full') return t('Not without the sandbox')
  if (cage === 'none') return t('This computer has no sandbox')
  return ''
}

/** The grant a tool works with now: its own when it is still open, else the nearest one open. */
export function effectiveGrant(grant: ToolGrant, allowed: readonly ToolGrant[]): ToolGrant {
  if (allowed.includes(grant)) return grant
  return allowed.includes('session') ? 'session' : 'ask'
}

/** Only programs are run; libraries, SDKs and managers' folders are read. */
export function isRunnable(tool: Pick<ComputerTool, 'kind'>): boolean {
  return tool.kind === 'program'
}

export type SetSwitch = { checked: boolean; mixed: boolean }

/** A set's switch: on when all of it is on, half when some. */
export function setSwitch(set: ToolSet): SetSwitch {
  const on = set.tools.filter(tool => tool.enabled).length
  return { checked: on > 0 && on === set.tools.length, mixed: on > 0 && on < set.tools.length }
}

/** One quiet line for a folded set: what is on of it, or the first things in it. */
export function setSummary(set: ToolSet): string {
  const on = set.tools.filter(tool => tool.enabled)
  const named = (on.length > 0 ? on : set.tools).slice(0, 3).map(tool => (tool.version ? `${tool.name} ${tool.version}` : tool.name))
  const rest = (on.length > 0 ? on.length : set.tools.length) - named.length
  const list = rest > 0 ? `${named.join(', ')} +${rest}` : named.join(', ')
  if (on.length === 0) return list
  return t('{on} of {all} on: {list}', { on: on.length, all: set.tools.length, list })
}

export function runResultWords(result: ToolRunResult): string {
  switch (result) {
    case 'succeeded': return t('Done')
    case 'failed': return t('Failed')
    case 'denied': return t('Denied')
    case 'stopped': return t('Stopped')
    case 'timedOut': return t('Took too long')
  }
}

export function runResultTone(result: ToolRunResult): DotTone {
  switch (result) {
    case 'succeeded': return 'ok'
    case 'failed': return 'broken'
    case 'timedOut': return 'attention'
    case 'denied': return 'off'
    case 'stopped': return 'off'
  }
}

export function allowedByWords(by: NonNullable<ToolRun['allowedBy']>): string {
  switch (by) {
    case 'always': return t('allowed always')
    case 'session': return t('allowed for the session')
    case 'once': return t('allowed once')
  }
}

/** The command as the person reads it: the program, then its arguments, a long one quoted. */
export function commandLine(program: string, args: readonly string[]): string {
  return [program, ...args.map(arg => (/[\s"']/.test(arg) ? JSON.stringify(arg) : arg))].join(' ')
}

/** The last part of a path: the name a tool of the person's own gets unless they type one. */
export function nameFromPath(path: string): string {
  const parts = path.replace(/\/+$/, '').split('/')
  return (parts[parts.length - 1] ?? '').replace(/\.app$/, '')
}
