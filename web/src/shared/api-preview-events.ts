/* Sample events for the browser preview and the review build (`api-preview.ts`):
   a calm day of a machine. Never used by the app with its core. */
import type { EventsApi, MachineEventRow } from './api-types'

const MIN = 60

function sample(now: number): MachineEventRow[] {
  return [
    { at: now - 2 * MIN, kind: 'memory_returned', count: 3 },
    { at: now - 25 * MIN, kind: 'sync_conflict', facts: { project: 'app', count: '1' } },
    { at: now - 48 * MIN, kind: 'harness_updated', facts: { harness: 'Claude Code', version: '1.0.31' } },
    { at: now - 50 * MIN, kind: 'exit_back' },
    { at: now - 54 * MIN, kind: 'exit_down', facts: { why: 'refused' } },
    { at: now - 70 * MIN, kind: 'browser_opened' },
    { at: now - 90 * MIN, kind: 'signed_in', facts: { harness: 'Codex' } },
    { at: now - 3 * 60 * MIN, kind: 'started', facts: { by: 'you' } },
    { at: now - 20 * 60 * MIN, kind: 'stopped', facts: { by: 'idle' } },
    { at: now - 21 * 60 * MIN, kind: 'browser_failed', facts: { why: 'timed_out' }, detail: 'no screen within 30 s' },
    { at: now - 22 * 60 * MIN, kind: 'privacy_checked', facts: { findings: '0' } },
    { at: now - 26 * 60 * MIN, kind: 'started', facts: { by: 'outside' } },
  ]
}

export function previewEventsApi(later: <T>(value: T) => Promise<T>): EventsApi {
  return {
    machineEvents: (id, limit) => later(id === 'scratch' ? [] : sample(Math.floor(Date.now() / 1000)).slice(0, limit)),
    onMachineEvents: () => () => {},
  }
}
