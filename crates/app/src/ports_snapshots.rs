//! Port for per-profile APFS copy-on-write disk snapshots.

use anclav_domain::{ProfileId, SnapshotId, SnapshotMeta};

use crate::ports::PortResult;

/// Persists and restores APFS copy-on-write disk snapshots for local profiles.
pub trait SnapshotStore {
    /// Lists valid snapshots for `id`, sorted newest-first.
    fn list(&self, id: &ProfileId) -> PortResult<Vec<SnapshotMeta>>;
    /// Checks the restore source and reads its metadata (`None` when absent).
    fn get(&self, id: &ProfileId, snapshot_id: &SnapshotId) -> PortResult<Option<SnapshotMeta>>;
    /// Returns whether `id` currently has an initialized disk (`disk.raw` or `vault.sparsebundle`).
    fn has_disk(&self, id: &ProfileId, encrypted: bool) -> PortResult<bool>;
    /// Atomically clones the live disk (or sparsebundle) into `<profile_dir>/snapshots/<snapshot_id>/`.
    fn create(
        &self,
        id: &ProfileId,
        snapshot_id: &SnapshotId,
        name: &str,
        created_at_secs: u64,
        encrypted: bool,
    ) -> PortResult<SnapshotMeta>;
    /// Crash-safely clones `snapshot_id` to a staging sibling and swaps it onto the live disk.
    /// `backup` identifies the snapshot just created under the same profile lock.
    fn restore(
        &self,
        id: &ProfileId,
        snapshot_id: &SnapshotId,
        encrypted: bool,
        backup: Option<&SnapshotMeta>,
    ) -> PortResult<()>;
    /// Removes `snapshot_id`, returning `true` if it existed and was removed.
    fn delete(&self, id: &ProfileId, snapshot_id: &SnapshotId) -> PortResult<bool>;
    /// Under the profile lock, put the plain disk back after an interrupted restore
    /// before encryption creates a container. Stores with atomic restores need no work.
    fn recover_before_encryption(&self, _id: &ProfileId) -> PortResult<()> {
        Ok(())
    }
    /// Removes stale `.creating-*` and `.deleting-*` temp directories left under
    /// `<profile_dir>/snapshots/` from interrupted snapshot operations.
    fn purge_stale_temp_dirs(&self, id: &ProfileId) -> PortResult<()> {
        let _ = id;
        Ok(())
    }
}
