/* Human-readable formatting for smart idle auto-stop status (ADR 0033).
   Pure functions computing local countdowns from `stopAtS` without IPC polling. */
import type { IdleReason, IdleStatus, ProfileSummary } from './api-types'
import { t } from './i18n'

/** Running non-DirectHost profiles currently in their 60s grace countdown, soonest first. */
export function selectGraceProfiles(profiles: readonly ProfileSummary[]): ProfileSummary[] {
  return profiles
    .filter(p => p.state === 'running' && p.runtimeMode !== 'direct_host' && p.idle?.state === 'grace')
    .sort((a, b) => (a.idle?.stopAtS ?? Number.POSITIVE_INFINITY) - (b.idle?.stopAtS ?? Number.POSITIVE_INFINITY) || a.id.localeCompare(b.id))
}

export type IdleTone = 'muted' | 'active' | 'warn'

export type IdleDescription = {
  label: string
  tone: IdleTone
}

/** Whole seconds remaining until `stopAtS` (Unix seconds), clamped to `>= 0`. */
export function secondsRemaining(stopAtS: number | undefined, nowMs: number): number | null {
  if (stopAtS === undefined || !Number.isFinite(stopAtS)) return null
  return Math.max(0, Math.ceil(stopAtS - nowMs / 1000))
}

/** Compact countdown text: `45s`, `18m`, `1h 12m`, or `<1m` when `coarse` is set. */
export function formatCountdown(seconds: number, opts?: { coarse?: boolean }): string {
  const s = Math.max(0, Math.round(seconds))
  if (s < 60) {
    return opts?.coarse ? t('<1m') : t('{n}s', { n: s })
  }
  if (s < 3600) {
    return t('{n}m', { n: Math.floor(s / 60) })
  }
  const h = Math.floor(s / 3600)
  const m = Math.floor((s % 3600) / 60)
  return m === 0 ? t('{n}h', { n: h }) : t('{h}h {m}m', { h, m })
}

/** Human-readable label for the activity signal keeping a machine awake. */
export function describeIdleReason(reason: IdleReason, cpuPercent?: number): string {
  switch (reason) {
    case 'network': return t('network traffic')
    case 'cpu': return cpuPercent !== undefined ? t('CPU {n}%', { n: cpuPercent }) : t('CPU load')
    case 'ssh': return t('SSH activity')
    case 'terminal': return t('terminal input')
    case 'browser': return t('browser activity')
    case 'sync': return t('file sync')
    case 'install': return t('installing')
    case 'port_forward': return t('port traffic')
    case 'host_build': return t('bridge to this computer')
    case 'snooze': return t('snoozed')
  }
}

/** Full live status label and semantic tone for a running microVM profile. */
export function describeIdleStatus(idle: IdleStatus | undefined, nowMs: number): IdleDescription {
  if (!idle) return { label: t('Auto-stop ready'), tone: 'muted' }

  switch (idle.state) {
    case 'keep_awake':
      return { label: t('Keep awake'), tone: 'muted' }
    case 'disabled':
      return { label: t('Auto-stop off'), tone: 'muted' }
    case 'grace': {
      const rem = secondsRemaining(idle.stopAtS, nowMs)
      const label = rem !== null
        ? t('Stopping in {time}', { time: formatCountdown(rem) })
        : t('Stopping soon')
      return { label, tone: 'warn' }
    }
    case 'idle': {
      const rem = secondsRemaining(idle.stopAtS, nowMs)
      if (rem === null) return { label: t('Idle'), tone: 'muted' }
      const time = formatCountdown(rem, { coarse: true })
      const label = idle.lastReason === 'snooze'
        ? t('Snoozed · stops in {time}', { time })
        : t('Stops in {time}', { time })
      return { label, tone: 'muted' }
    }
    case 'active': {
      if (idle.lastReason) {
        return { label: t('Active · {reason}', { reason: describeIdleReason(idle.lastReason, idle.cpuPercent) }), tone: 'active' }
      }
      if (idle.cpuPercent !== undefined && idle.cpuPercent > 0) {
        return { label: t('Active · {reason}', { reason: t('CPU {n}%', { n: idle.cpuPercent }) }), tone: 'active' }
      }
      return { label: t('Active', undefined, 'idle'), tone: 'active' }
    }
  }
}

/** Compact chip text for a running non-DirectHost row in the menu bar tray. */
export function formatTrayIdleBadge(idle: IdleStatus | undefined, nowMs: number): IdleDescription | null {
  if (!idle) return null
  if (idle.state === 'grace') {
    const rem = secondsRemaining(idle.stopAtS, nowMs)
    return { label: rem !== null ? formatCountdown(rem) : t('Stopping'), tone: 'warn' }
  }
  if (idle.state === 'idle') {
    const rem = secondsRemaining(idle.stopAtS, nowMs)
    return { label: rem !== null ? formatCountdown(rem, { coarse: true }) : t('Idle'), tone: 'muted' }
  }
  if (idle.state === 'keep_awake') {
    return { label: t('Keep awake'), tone: 'muted' }
  }
  return null
}
