/* Whether the exit lets the agents through (ADR 0022), in words: a host's
   short reason when it does not, the check's one-line summary, and the hosts
   a harness needs that fail (for its row in «Providers»). */
import type { ExitKind, ExitReach, ReachHost } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { whyWords } from '~/shared/network-words'
import { agoWords } from '~/shared/profile-words'

export const reachOk = (h: ReachHost) => h.outcome === 'open'

/** Why a host is not reached, in two or three words; `null` when it is. */
export function reachReason(h: ReachHost, exit: ExitKind): string | null {
  switch (h.outcome) {
    case 'open': return null
    case 'refused': return exit === 'http' || exit === 'socks5' ? t('The proxy refuses') : t('Refused')
    case 'unreachable': return t('Unreachable')
    case 'timedOut': return t('Not answering')
    case 'notResolved': return t('Name not found')
    // The proxy itself (its login, its address): said as the rest of «Network» says it.
    case 'exitDown': return (h.why && whyWords(h.why)) || t('The exit does not work')
  }
}

/** «All 7 reachable · 2 min ago»; «2 of 7 not reachable · just now». */
export function reachSummary(reach: ExitReach): string | null {
  const hosts = reach.hosts ?? []
  if (reach.state !== 'checked') return null
  if (hosts.length === 0) return t('No agents installed')
  const failing = hosts.filter(h => !reachOk(h)).length
  const result = failing === 0
    ? tn(hosts.length, { one: '{n} host reachable', other: 'All {n} reachable' })
    : t('{failing} of {n} not reachable', { failing, n: hosts.length })
  return reach.at ? `${result} · ${agoWords(reach.at)}` : result
}

/** The hosts `harness` needs that the last check found closed. */
export function failingFor(reach: ExitReach | null | undefined, harness: string): ReachHost[] {
  if (reach?.state !== 'checked') return []
  return (reach.hosts ?? []).filter(h => !reachOk(h) && h.harnesses.includes(harness))
}
