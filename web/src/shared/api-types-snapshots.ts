/* Types for local APFS CoW disk snapshots (`apps/desktop/src/snapshots.rs`). */

export type SnapshotView = {
  id: string
  name: string
  createdAtSecs: number
  encrypted: boolean
  sizeBytes: number
}

export type SnapshotsApi = {
  /** Lists snapshots for a local profile, newest first. */
  listSnapshots(id: string): Promise<SnapshotView[]>
  /** Takes an instant APFS CoW snapshot of a stopped local profile's disk. */
  createSnapshot(id: string, name?: string | null): Promise<SnapshotView>
  /** Crash-safely restores a stopped local profile's disk to `snapshotId`. */
  restoreSnapshot(id: string, snapshotId: string, withBackup?: boolean): Promise<SnapshotView>
  /** Deletes a saved disk snapshot. */
  deleteSnapshot(id: string, snapshotId: string): Promise<void>
}
