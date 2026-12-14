/* Sample data of the main Overview for the browser preview and the review
   build (`api-preview.ts`): a week of use for the sample profiles. Never used
   by the app with its core. */
import type { DayTotals, Glance, Overview } from './api-types'

const DAY_MS = 86_400_000
const HOUR_S = 3600
/** Hours of use per day, oldest first, per sample profile. */
const HOURS: Record<string, number[]> = {
  'client-a': [2, 3.5, 0, 4, 5.2, 1.5, 2.2],
  personal: [0, 1, 0.5, 0, 0, 2, 0],
  scratch: [0, 0, 0, 0, 0, 0, 0],
}

function days(id: string, from: number): DayTotals[] {
  return (HOURS[id] ?? []).flatMap((h, i) => (h === 0 ? [] : [{
    day: from + i,
    activeS: Math.round(h * HOUR_S),
    sent: Math.round(h * 40_000_000),
    received: Math.round(h * 180_000_000),
    blocked: Math.round(h * 23),
  }]))
}

function glance(id: string, from: number, running: boolean): Glance {
  const today = Math.floor(Date.now() / DAY_MS)
  return {
    id,
    days: days(id, from),
    busySince: running ? Math.floor(Date.now() / 1000) - 25 * 60 : undefined,
    lastUsed: id === 'scratch' ? undefined : (today - 1) * DAY_MS / 1000,
    blockedBy: id === 'client-a'
      ? [{ name: 'Claude Code', count: 214 }, { name: 'Codex', count: 61 }, { name: 'ads.example', count: 9 }]
      : [],
    harnesses: id === 'scratch' ? [] : [{ id: 'claude-code', title: 'Claude Code' }, { id: 'codex', title: 'Codex' }],
    updates: id === 'personal' ? 1 : 0,
    checked: running,
    leak: false,
  }
}

export function previewOverview(from: number, running: (id: string) => boolean): Overview {
  return {
    profiles: Object.keys(HOURS).map(id => glance(id, from, running(id))),
    disk: { profiles: 6_300_000_000, images: 2_100_000_000 },
  }
}
