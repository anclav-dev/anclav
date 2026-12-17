/* Pure filtering, counting, and formatting rules for the Network tab's
   «Agent access» and «Connection log» views. No React, easy to unit-test. */
import type { ConnectionRow, ExitKind, ReachHost } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { whyWords } from '~/shared/network-words'
import type { DotTone } from '~/shared/ui/dot'
import { clockText } from '~/shared/format'

import type { ConnectionGroup } from './connection-groups'
import { reachOk, reachReason } from './reach-words'

export const ALL_PROVIDERS = '*'

export type ReachStatusFilter = 'all' | 'reachable' | 'unreachable'
export type ConnectionStatusFilter = 'all' | 'allowed' | 'blocked'

const HARNESS_TITLE: Record<string, string> = {
  'claude-code': 'Claude Code',
  codex: 'Codex CLI',
  antigravity: 'Antigravity CLI',
  copilot: 'GitHub Copilot CLI',
  cursor: 'Cursor agent',
  kimi: 'Kimi Code',
  opencode: 'OpenCode',
}

/** Human-readable name for a harness id, falling back to the raw id. */
export function harnessLabel(id: string): string {
  return HARNESS_TITLE[id] ?? id
}

/** Host label, hiding the default HTTPS port 443. */
export function reachHostName(h: ReachHost): string {
  return h.port === 443 ? h.host : `${h.host}:${h.port}`
}

/** Distinct harnesses present across the checked hosts, sorted by display label. */
export function reachProviders(hosts: readonly ReachHost[]): { id: string; label: string }[] {
  const ids = new Set<string>()
  for (const h of hosts) {
    for (const id of h.harnesses) {
      if (id) ids.add(id)
    }
  }
  return [...ids]
    .map(id => ({ id, label: harnessLabel(id) }))
    .sort((a, b) => a.label.localeCompare(b.label))
}

/** Live status counts for the Agent access filter pills. */
export function reachCounts(hosts: readonly ReachHost[]): {
  all: number
  reachable: number
  unreachable: number
} {
  let reachable = 0
  for (const h of hosts) {
    if (reachOk(h)) reachable += 1
  }
  return { all: hosts.length, reachable, unreachable: hosts.length - reachable }
}

/** Filters checked agent hosts by status, provider/harness, and search query. */
export function filterReachHosts(
  hosts: readonly ReachHost[],
  opts: {
    query: string
    status: ReachStatusFilter
    provider: string
    exit: ExitKind
  },
): ReachHost[] {
  const needle = opts.query.trim().toLowerCase()
  return hosts.filter(h => {
    const ok = reachOk(h)
    if (opts.status === 'reachable' && !ok) return false
    if (opts.status === 'unreachable' && ok) return false
    if (opts.provider !== ALL_PROVIDERS && !h.harnesses.includes(opts.provider)) return false
    if (!needle) return true
    const reason = reachReason(h, opts.exit) ?? ''
    const fields = [
      reachHostName(h),
      h.host,
      h.detail ?? '',
      reason,
      ...h.harnesses,
      ...h.harnesses.map(harnessLabel),
      ...h.endpoints,
    ]
    return fields.some(f => f.toLowerCase().includes(needle))
  })
}

export const CONNECTION_TONE: Record<ConnectionRow['verdict'], DotTone> = {
  allowed: 'ok',
  refused: 'broken',
  failed: 'attention',
}

export function connectionVerdictWord(verdict: ConnectionRow['verdict']): string {
  if (verdict === 'allowed') return t('Allowed')
  if (verdict === 'refused') return t('Refused')
  return t('Failed')
}

/** What a connection's verdict means (the hint on its dot). */
export function connectionVerdictHint(verdict: ConnectionRow['verdict']): string {
  if (verdict === 'allowed') return t('Went through the exit')
  if (verdict === 'refused') return t('Stopped by a block rule')
  return t('The exit could not connect to it')
}

/** The hint on «Block» / «Unblock» next to a connection. */
export function blockHint(blocked: boolean): string {
  return blocked ? t('Let this site and its subdomains through again') : t('Refuse this site and its subdomains at the exit')
}

export function connectionClock(at: number): string {
  return clockText(at * 1000, { seconds: true })
}

/** Host label for a connection row, including port when present. */
export function connectionHostName(row: ConnectionRow): string {
  return row.port === undefined ? row.host : `${row.host}:${row.port}`
}

/** Whether a connection did not go through (refused by policy or failed at exit). */
export function isConnectionBlocked(row: ConnectionRow): boolean {
  return row.verdict !== 'allowed'
}

/** Live verdict counts for the Connection log filter pills. */
export function connectionCounts(groups: readonly ConnectionGroup[]): {
  all: number
  allowed: number
  blocked: number
} {
  let allowed = 0
  for (const g of groups) {
    if (g.row.verdict === 'allowed') allowed += 1
  }
  return { all: groups.length, allowed, blocked: groups.length - allowed }
}

/** One-line summary for the inline Connection log card. */
export function connectionsSummary(groups: readonly ConnectionGroup[]): string {
  const { all, blocked } = connectionCounts(groups)
  const total = tn(all, { one: '{n} connection', other: '{n} connections' })
  return blocked > 0 ? `${total} · ${t('{n} blocked', { n: blocked })}` : total
}

/** Filters grouped connection rows by verdict and search query (host, agent preset, or reason). */
export function filterConnections(
  groups: readonly ConnectionGroup[],
  opts: {
    query: string
    status: ConnectionStatusFilter
  },
): ConnectionGroup[] {
  const needle = opts.query.trim().toLowerCase()
  return groups.filter(({ row }) => {
    const blocked = isConnectionBlocked(row)
    if (opts.status === 'allowed' && blocked) return false
    if (opts.status === 'blocked' && !blocked) return false
    if (!needle) return true
    const reason = row.verdict === 'allowed' ? '' : whyWords(row.why ?? '', row.preset)
    const fields = [
      connectionHostName(row),
      row.host,
      row.preset ?? '',
      row.verdict,
      reason,
    ]
    return fields.some(f => f.toLowerCase().includes(needle))
  })
}
