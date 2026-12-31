//! Use cases for instant APFS copy-on-write disk snapshots and crash-safe 1-click rollback.
//!
//! Safety invariants:
//! - Every mutating operation (`create`, `restore`, `delete`) holds `Locked::take`.
//! - `create` and `restore` refuse running profiles (`AppError::Running`), remote
//!   profiles (`AppError::OnServer`), and mounted encrypted containers (`ContainerMounted`).
//! - `create` refuses profiles without an initialized disk (`NoDisk`) and enforces the
//!   per-profile cap (`SNAPSHOTS_MAX_PER_PROFILE`).
//! - `restore` refuses any mismatch between `snapshot.encrypted` and `profile.encrypted`.

use std::time::{SystemTime, UNIX_EPOCH};

use anclav_domain::{
    ProfileId, SNAPSHOTS_MAX_PER_PROFILE, SnapshotError, SnapshotId, SnapshotMeta, default_snapshot_name,
    validate_snapshot_name,
};

use crate::error::{AppError, StepExt};
use crate::ports::{LocalCrypt, MachineRuntime, ProfileStore, RuntimeStatus, SnapshotStore};
use crate::stored::{Locked, load};

#[derive(Debug)]
pub struct SnapshotService<'a, P, R, C, S> {
    pub profiles: &'a P,
    pub runtime: &'a R,
    pub crypt: &'a C,
    pub snapshots: &'a S,
}

impl<P: ProfileStore, R: MachineRuntime, C: LocalCrypt, S: SnapshotStore> SnapshotService<'_, P, R, C, S> {
    /// Lists all snapshots for a local profile, sorted newest-first.
    pub fn list(&self, id: &ProfileId) -> Result<Vec<SnapshotMeta>, AppError> {
        let profile = load(self.profiles, id)?;
        if !profile.location.is_local() {
            return Err(AppError::OnServer(id.clone()));
        }
        let mut items = self.snapshots.list(id).step("list snapshots")?;
        items.sort_by(|a, b| {
            b.created_at_secs
                .cmp(&a.created_at_secs)
                .then_with(|| b.id.cmp(&a.id))
        });
        Ok(items)
    }

    /// Creates an APFS copy-on-write snapshot of a stopped local profile's disk.
    pub fn create(&self, id: &ProfileId, name: Option<&str>) -> Result<SnapshotMeta, AppError> {
        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        self.create_at(id, name, now_secs)
    }

    /// Creates a snapshot using an explicit Unix timestamp (used by tests for deterministic ordering).
    pub fn create_at(
        &self,
        id: &ProfileId,
        name: Option<&str>,
        created_at_secs: u64,
    ) -> Result<SnapshotMeta, AppError> {
        let locked = Locked::take(self.profiles, id)?;
        let profile = locked.load()?;
        if !profile.location.is_local() {
            return Err(AppError::OnServer(id.clone()));
        }
        if let RuntimeStatus::Running { .. } = self.runtime.status(id).step("machine status")? {
            return Err(AppError::Running(id.clone()));
        }
        if self.crypt.is_mounted(id) {
            return Err(AppError::Snapshot(SnapshotError::ContainerMounted));
        }
        self.create_locked(id, profile.encrypted, name, created_at_secs)
    }

    fn create_locked(
        &self,
        id: &ProfileId,
        encrypted: bool,
        name: Option<&str>,
        created_at_secs: u64,
    ) -> Result<SnapshotMeta, AppError> {
        let label = match name {
            Some(raw) => validate_snapshot_name(raw)?,
            None => default_snapshot_name(created_at_secs),
        };
        if !self
            .snapshots
            .has_disk(id, encrypted)
            .step("check profile disk")?
        {
            return Err(AppError::Snapshot(SnapshotError::NoDisk));
        }
        let existing = self.snapshots.list(id).step("list snapshots")?;
        if existing.len() >= SNAPSHOTS_MAX_PER_PROFILE {
            return Err(AppError::Snapshot(SnapshotError::TooMany {
                max: SNAPSHOTS_MAX_PER_PROFILE,
            }));
        }
        let mut rng = rand::rng();
        let mut snapshot_id = SnapshotId::generate(created_at_secs, &mut rng);
        while existing.iter().any(|s| s.id == snapshot_id) {
            snapshot_id = SnapshotId::generate(created_at_secs, &mut rng);
        }
        self.snapshots
            .create(id, &snapshot_id, &label, created_at_secs, encrypted)
            .step("create snapshot")
    }

    /// Crash-safely restores a stopped local profile's disk to `snapshot_id`.
    pub fn restore(&self, id: &ProfileId, snapshot_id: &SnapshotId) -> Result<SnapshotMeta, AppError> {
        self.restore_with_options(id, snapshot_id, false)
            .map(|(restored, _)| restored)
    }

    /// Keep a normal, restorable snapshot of the current disk when requested.
    /// Both operations share the profile lock, including the snapshot limit check.
    pub fn restore_with_options(
        &self,
        id: &ProfileId,
        snapshot_id: &SnapshotId,
        with_backup: bool,
    ) -> Result<(SnapshotMeta, Option<SnapshotMeta>), AppError> {
        let locked = Locked::take(self.profiles, id)?;
        let profile = locked.load()?;
        if !profile.location.is_local() {
            return Err(AppError::OnServer(id.clone()));
        }
        if let RuntimeStatus::Running { .. } = self.runtime.status(id).step("machine status")? {
            return Err(AppError::Running(id.clone()));
        }
        if self.crypt.is_mounted(id) {
            return Err(AppError::Snapshot(SnapshotError::ContainerMounted));
        }
        let meta = self
            .snapshots
            .get(id, snapshot_id)
            .step("read snapshot metadata")?
            .ok_or_else(|| AppError::Snapshot(SnapshotError::NotFound(snapshot_id.clone())))?;
        if meta.encrypted != profile.encrypted {
            return Err(AppError::Snapshot(SnapshotError::EncryptionMismatch));
        }
        let backup = if with_backup {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let name = format!("Before restore {snapshot_id}");
            Some(self.create_locked(id, profile.encrypted, Some(&name), now)?)
        } else {
            None
        };
        let apply = || -> Result<(), AppError> {
            // Any snapshot restore can leave the sync base out of step with the host
            // or guest (including encrypted containers after an unclean stop).
            // Persist the new generation first so even a crash after the swap
            // cannot turn the rollback into edits and deletions on the host.
            let reset_sync = !profile.projects.is_empty();
            if reset_sync {
                let generation = rand::random();
                locked.update(|current| {
                    for project in &mut current.projects {
                        project.binding =
                            anclav_domain::Project::binding_after_restore(&project.binding, generation);
                    }
                    Ok(())
                })?;
            }
            if let Err(err) = self
                .snapshots
                .restore(id, snapshot_id, profile.encrypted, backup.as_ref())
                .step("restore snapshot")
            {
                if reset_sync {
                    // Best-effort rollback so a secondary save error never masks `err`.
                    let _ = self.profiles.save(&profile);
                }
                return Err(err);
            }
            let mut state = self.profiles.state(id).step("read machine state")?;
            state.applied_revision = None;
            state.harness_permissions = None;
            self.profiles
                .set_state(id, &state)
                .step("reset applied machine state")
        };
        apply().map_err(|error| match &backup {
            Some(saved) => AppError::Snapshot(SnapshotError::RestoreAfterBackup {
                id: saved.id.clone(),
                reason: error.to_string(),
            }),
            None => error,
        })?;
        Ok((meta, backup))
    }

    /// Deletes `snapshot_id` for a local profile under the profile lock.
    pub fn delete(&self, id: &ProfileId, snapshot_id: &SnapshotId) -> Result<(), AppError> {
        let locked = Locked::take(self.profiles, id)?;
        let profile = locked.load()?;
        if !profile.location.is_local() {
            return Err(AppError::OnServer(id.clone()));
        }
        let removed = self.snapshots.delete(id, snapshot_id).step("delete snapshot")?;
        if !removed {
            return Err(AppError::Snapshot(SnapshotError::NotFound(snapshot_id.clone())));
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "snapshots_tests.rs"]
mod tests;
