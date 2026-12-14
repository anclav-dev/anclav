/* The Overview across all profiles as the core sends it
   (apps/desktop/src/overview.rs); part of `api-types.ts`. Days are local
   calendar days: days since 1970-01-01 in this computer's time zone. */

/** One day of a machine (ADR 0020). */
export type DayTotals = {
  day: number
  /** Seconds something in the machine was in use. */
  activeS: number
  /** Bytes through its exit. */
  sent: number
  received: number
  /** Requests the presets and the profile's own list refused. */
  blocked: number
}

/** What refused: a preset by its harness's name, or a host. */
export type RefusedCount = { name: string; count: number }

export type HarnessTag = { id: string; title: string }

/** One profile at a glance. */
export type Glance = {
  id: string
  /** The days asked for, oldest first; a missing day had nothing. */
  days: DayTotals[]
  /** In use since then (seconds since the Unix epoch), while its machine runs. */
  busySince?: number
  lastUsed?: number
  /** What refused over those days, the most first. */
  blockedBy: RefusedCount[]
  harnesses: HarnessTag[]
  /** Installed harnesses with a newer version in the catalog. */
  updates: number
  /** A privacy check ran since its machine started. */
  checked: boolean
  /** Its last privacy check found this computer. */
  leak: boolean
  /** Actual disk bytes used by this profile's machine on this computer, if available. */
  diskBytes?: number
}

export type Overview = {
  profiles: Glance[]
  /** What the profiles' disks and the kept images really take, in bytes. */
  disk: { profiles: number; images: number }
}
