/* One-line summary and status tone for the combined profile ready check
   (`ReadyCheckRow.tsx`). Pure rules, no React. */
import type { NetworkReadyView, ReadyCheckView } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import type { DotTone } from '~/shared/ui/dot'
import { SEP } from '~/shared/ui/summary-row'

/** Status dot tone for the ready check row. */
export function readyTone(report: ReadyCheckView | null, checking: boolean): DotTone {
  if (checking || !report) return 'off'
  switch (report.status) {
    case 'ready': return 'ok'
    case 'warn': return 'attention'
    case 'fail': return 'broken'
    case 'stopped': return 'off'
  }
}

/** What the ready check's dot means. */
export function readyToneHint(tone: DotTone): string {
  switch (tone) {
    case 'ok': return t('Passed: the machine is isolated and agents reach what they need')
    case 'attention': return t('Passed with warnings: open it to see them')
    case 'broken': return t('Problems found: open it to see what to fix')
    default: return t('Not checked yet')
  }
}

function statusWord(status: ReadyCheckView['status']): string {
  switch (status) {
    case 'ready': return t('Ready')
    case 'warn': return t('Needs attention')
    case 'fail': return t('Failed')
    case 'stopped': return t('Stopped')
  }
}

/** Short network segment of the 1-line ready summary. */
export function readyNetworkSummary(network: NetworkReadyView): string | null {
  switch (network.state) {
    case 'endpoints':
      return network.total > 0
        ? t('{reachable}/{total} endpoints', { reachable: network.reachable, total: network.total })
        : t('No agent endpoints')
    case 'offline': return t('Offline')
    case 'exitVerified': return t('Exit verified')
    case 'skipped': return t('Agents off')
    case 'tunnel': return t('WireGuard tunnel')
    case 'tor': return t('Tor network')
    case 'elsewhere': return t('On a server')
    case 'exitDown': return t('Exit down')
  }
}

/** Crisp 1-line summary: «Ready · 0 leaks · 7/7 endpoints», «Ready · 0 leaks · Offline», … */
export function readySummary(report: ReadyCheckView): string {
  const parts: string[] = [statusWord(report.status)]
  if (report.isolation.state !== 'stopped') {
    parts.push(tn(report.isolation.leaks, { one: '{n} leak', other: '{n} leaks' }))
  }
  const net = report.status === 'stopped' && report.network.state === 'skipped'
    ? null
    : readyNetworkSummary(report.network)
  if (net) parts.push(net)
  return parts.join(SEP)
}

/** Whether the report has expandable findings, host rows, or exit-down detail. */
export function hasReadyDetails(report: ReadyCheckView): boolean {
  return (report.isolation.findings?.length ?? 0) > 0
    || (report.network.hosts?.length ?? 0) > 0
    || report.network.state === 'exitDown'
}
