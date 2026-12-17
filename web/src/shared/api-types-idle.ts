/* Smart idle auto-stop status and per-profile overrides (ADR 0033).
   Mirrors `IdleStatus` (`camelCase` fields) and `IdleState` / `IdleReason`
   (`snake_case` variants) from `apps/desktop/src/views.rs`. */

export type IdleState = 'active' | 'idle' | 'grace' | 'keep_awake' | 'disabled'

/** Why a stopped machine was stopped automatically (`views.rs` `StopReason`). */
export type StopReason = 'idle' | 'lowBattery'

export type IdleReason =
  | 'network' | 'cpu' | 'ssh' | 'terminal' | 'browser'
  | 'sync' | 'install' | 'port_forward' | 'host_build' | 'snooze'

export type IdleStatus = {
  state: IdleState
  lastReason?: IdleReason
  stopAtS?: number
  cpuPercent?: number
}

export type IdleApi<P> = {
  /** Persists per-profile `keep_awake` and updates a running microVM live. */
  setProfileKeepAwake(id: string, keepAwake: boolean): Promise<P>
  /** Extends a running microVM's idle deadline by `minutes` in memory. */
  snoozeProfileIdle(id: string, minutes: number): Promise<void>
}
