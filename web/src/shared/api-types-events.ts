/* A profile's «Events» as the core sends them (apps/desktop/src/events.rs,
   the domain's `MachineEvent`; ADR 0026); part of `api-types.ts`. */

/** What happened; the page words each kind with its facts (`event-words`). */
export type MachineEventKind =
  | 'started' | 'stopped' | 'restarted' | 'start_failed' | 'failed'
  | 'image_older' | 'image_updated'
  | 'exit_changed' | 'exit_down' | 'exit_back' | 'reach_changed'
  | 'browser_installed' | 'browser_removed' | 'browser_opened' | 'browser_failed'
  | 'harness_installed' | 'harness_updated' | 'harness_removed' | 'harness_failed'
  | 'signed_in' | 'signed_out'
  | 'sync_conflict' | 'review_waiting'
  | 'memory_returned'
  | 'privacy_checked'
  | 'host_build_changed'
  | 'profile_exported' | 'profile_imported'
  | 'tool_ran'

export type MachineEventRow = {
  /** Seconds since the Unix epoch. */
  at: number
  kind: MachineEventKind
  /** Short facts by name: `by`, `harness`, `version`, `exit`, `why`, `project`, `count`… */
  facts?: Record<string, string>
  /** For «More»: an error's words, never a secret. */
  detail?: string
  /** How many times in a row (quiet kinds only); 1 when absent. */
  count?: number
}

export type EventsApi = {
  /** The newest `limit` events of the profile, newest first. */
  machineEvents(id: string, limit: number): Promise<MachineEventRow[]>
  /** A profile's events changed; read them again. */
  onMachineEvents(listener: (id: string) => void): () => void
}
