/* A server's state in one plain line and the one thing to do next (the top of
   its fold, its summary and `HealthLine`). Technical facts and fixes live
   under «More»; here only words a person needs, no «KVM» or «lingering».

   How machines run there (ADR 0019, ADR 0032): as separate virtual machines
   where the server has hardware virtualization, else in Direct VPS mode —
   directly on the server, one profile per server. A problem the server part's
   install fixes itself (`noLinger`) never makes a server a dead end. */
import type { ServerProblem, ServerView } from '~/shared/api'
import { t } from '~/shared/i18n'
import type { DotTone } from '~/shared/ui/dot'

export type ServerMode = 'vm' | 'direct'

/** What the person can do next; at most one, shown as the fold's action. */
export type ServerNext = 'check' | 'addKey' | 'install' | 'update' | null

export type ServerState = 'unchecked' | 'unreachable' | 'blocked' | 'install' | 'almost' | 'ready'

export type ServerStatus = {
  state: ServerState
  tone: DotTone
  /** One plain line: what works or what is wrong. */
  title: string
  /** One more line when the title needs it: what it means or what to do. */
  detail: string | null
  next: ServerNext
  /** How machines run there once ready; null when unknown or nowhere. */
  mode: ServerMode | null
}

/** The install turns this on itself. */
export const INSTALL_FIXES: readonly ServerProblem[] = ['noLinger']

function onlyInstallFixes(problems: readonly ServerProblem[]): boolean {
  return problems.every(p => INSTALL_FIXES.includes(p))
}

/** How machines run on a checked server, counting what the install fixes. */
export function serverMode(server: ServerView): ServerMode | null {
  if (server.health.state !== 'checked') return null
  if (server.supportsMicroVm || onlyInstallFixes(server.health.problems)) return 'vm'
  const direct = server.directProblems ?? []
  if (server.supportsDirectHost || (server.directProblems !== undefined && onlyInstallFixes(direct))) return 'direct'
  return null
}

function unreachable(server: ServerView): ServerStatus {
  const broken = { state: 'unreachable' as const, tone: 'broken' as const, mode: null }
  if (server.health.hop === 'route') {
    const fallback = server.via ? t('the other server')
      : server.route.kind === 'tor' ? t('Tor')
        : server.route.kind === 'wireguard' ? t('the WireGuard tunnel') : t('the proxy')
    return { ...broken, title: t('No connection through {route}', { route: server.route.endpoint ?? fallback }), detail: null, next: 'check' }
  }
  switch (server.health.refusal) {
    case 'keyRefused':
      return { ...broken, title: t('The server does not accept the app’s key yet'), detail: t('Add it once with the server’s password or your SSH key.'), next: 'addKey' }
    case 'keysOnly':
      return { ...broken, title: t('The server accepts keys only, and not the app’s key yet'), detail: t('Add it once with your SSH key.'), next: 'addKey' }
    case 'hostKeyChanged':
      return { ...broken, title: t('The server’s identity changed since the first connection'), detail: t('If the server was reinstalled, remove it and add it again.'), next: null }
    case 'noAnswer':
      return { ...broken, title: t('Nothing answers at this address and port'), detail: null, next: 'check' }
    default:
      return { ...broken, title: t('The server does not let the app in'), detail: null, next: 'check' }
  }
}

function modeWords(mode: ServerMode): string {
  return mode === 'vm'
    ? t('Each profile runs here as its own virtual machine.')
    : t('This server has no virtualization, so a profile runs directly on it (Direct VPS mode): one profile per server.')
}

export function serverStatus(server: ServerView): ServerStatus {
  const h = server.health
  if (h.state === 'unchecked') {
    return { state: 'unchecked', tone: 'off', title: t('Not checked yet'), detail: null, next: 'check', mode: null }
  }
  if (h.state === 'unreachable') return unreachable(server)
  const mode = serverMode(server)
  if (!mode) {
    return { state: 'blocked', tone: 'attention', title: t('Profiles cannot run on this server'), detail: t('What to change is under «More».'), next: null, mode }
  }
  if (!h.facts?.part) {
    return { state: 'install', tone: 'attention', title: t('Install the app’s part on the server to run profiles here'), detail: modeWords(mode), next: server.installable ? 'install' : null, mode }
  }
  if (!server.usable) {
    return { state: 'almost', tone: 'attention', title: t('Almost ready'), detail: t('What to change is under «More».'), next: null, mode }
  }
  return {
    state: 'ready',
    tone: h.facts.swap ? 'attention' : 'ok',
    title: mode === 'vm' ? t('Ready') : t('Ready in Direct VPS mode'),
    detail: modeWords(mode),
    next: server.partUpdate ? 'update' : null,
    mode,
  }
}

/** The short state for the server's row summary. */
export function serverStateWord(server: ServerView): string {
  const s = serverStatus(server)
  switch (s.state) {
    case 'unchecked': return t('Not checked yet')
    case 'unreachable': return t('Unreachable')
    case 'blocked': return t('Profiles cannot run here')
    case 'install': return t('Part not installed')
    case 'almost': return t('Needs attention')
    case 'ready': return s.mode === 'direct' ? t('Ready · Direct VPS') : t('Ready')
  }
}

/** What the server's dot means, as its hover hint; `restarted`: it restarted
 *  while machines ran there and they wait to be started again. */
export function serverToneHint(server: ServerView, restarted = false): string {
  const s = serverStatus(server)
  switch (s.state) {
    case 'unchecked': return t('The app has not connected to this server yet')
    case 'unreachable': return t('The app cannot get in to this server right now')
    case 'blocked': return t('Something on the server keeps profiles from running')
    case 'install': return t('Profiles can run here once the app’s part is on it')
    case 'almost': return t('One more change on the server, then profiles can run')
    case 'ready':
      if (restarted) return t('The server restarted; the machines that ran wait to start')
      return s.tone === 'ok'
        ? t('Profiles can run on this server')
        : t('Works, but the machines’ memory may be written to its disk')
  }
}
