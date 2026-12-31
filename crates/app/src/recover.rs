//! What a step cut short left on disk (ADR 0036): a kill, a crash, a quit or a
//! power loss in the middle of a clone, an encryption or a snapshot restore,
//! or a machine that ended while no process that started it was there to clean
//! up after it. Each such step leaves a state on disk that says so; this puts
//! it right, under each profile's lock, so never in the middle of a step that
//! is still running in another process (each holds that lock).

use anclav_domain::{ProfileId, ProfileSecrets};

use crate::error::{AppError, StepExt};
use crate::ports::{
    HostInfo, LocalCrypt, MachineDisks, MachineRuntime, ProfileStore, RuntimeStatus, SecretVault,
    SnapshotStore, SshKeys,
};
use crate::profiles::{ProfileService, drop_interrupted_container};
use crate::stored::Locked;

/// What [`ProfileService::recover_interrupted`] put right, and what it could not.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Recovered {
    /// Clones cut short, removed.
    pub removed: Vec<ProfileId>,
    /// Encrypted containers of stopped machines let go (locked again).
    pub detached: Vec<ProfileId>,
    /// What failed (`<profile>: <why>`).
    pub failed: Vec<String>,
}

/// What the recovery works with besides the profiles and their secrets.
#[derive(Debug)]
pub struct RecoverWith<'a, R, D, K, C, N> {
    pub runtime: &'a R,
    pub disks: &'a D,
    pub keys: &'a K,
    pub crypt: &'a C,
    pub snapshots: &'a N,
}

impl<S: ProfileStore, H: HostInfo, V: SecretVault> ProfileService<'_, S, H, V> {
    /// Puts right what an interrupted step left, profile by profile (each
    /// failure is reported, the others go on): a clone not made whole is
    /// removed; an interrupted snapshot restore is undone (the disk back as it
    /// was); a container an interrupted encryption made is let go and removed;
    /// the container of a stopped encrypted machine is locked again. Run at
    /// the app's start (and every hour) and by `anclav doctor`.
    pub fn recover_interrupted<R, D, K, C, N>(&self, with: &RecoverWith<'_, R, D, K, C, N>) -> Recovered
    where
        R: MachineRuntime,
        D: MachineDisks,
        K: SshKeys,
        C: LocalCrypt,
        N: SnapshotStore,
    {
        let mut out = Recovered::default();
        let unfinished = self.store.unfinished().unwrap_or_default();
        for id in &unfinished {
            match self.remove_unfinished(id, with) {
                Ok(true) => out.removed.push(id.clone()),
                Ok(false) => {}
                Err(e) => out.failed.push(format!("{id}: {e}")),
            }
        }
        let profiles = match self.store.list() {
            Ok(all) => all,
            Err(e) => {
                out.failed.push(format!("the profiles: {e}"));
                return out;
            }
        };
        for p in profiles.iter().filter(|p| p.location.is_local()) {
            match self.settle_local(&p.id, with) {
                Ok(true) => out.detached.push(p.id.clone()),
                Ok(false) => {}
                Err(e) => out.failed.push(format!("{}: {e}", p.id)),
            }
        }
        out
    }

    /// Locks the attached container of local profile `id` again once its
    /// machine stopped, whoever started it (a command that ended, an MCP
    /// server gone) and however it stopped (its own idle stop, a power-off in
    /// the guest). For any front end's status read that finds it stopped;
    /// `true` when it was let go. Never waits: a profile whose lock another
    /// step holds (a start, an encryption, a clone) uses its container, and
    /// that step locks it again itself.
    pub fn lock_stopped_container(
        &self,
        id: &ProfileId,
        runtime: &impl MachineRuntime,
        crypt: &impl LocalCrypt,
    ) -> Result<bool, AppError> {
        if !crypt.is_mounted(id) {
            return Ok(false);
        }
        let Some(_locked) = Locked::try_take(self.store, id)? else {
            return Ok(false);
        };
        if !crypt.is_mounted(id) {
            return Ok(false);
        }
        if let RuntimeStatus::Running { .. } = runtime.status(id).step("machine status")? {
            return Ok(false);
        }
        crypt.detach(id)?;
        Ok(true)
    }

    /// Removes profile `id` when it is still marked unfinished under its lock
    /// (a clone running in another process holds that lock until it is whole).
    fn remove_unfinished<R, D, K, C, N>(
        &self,
        id: &ProfileId,
        with: &RecoverWith<'_, R, D, K, C, N>,
    ) -> Result<bool, AppError>
    where
        R: MachineRuntime,
        D: MachineDisks,
        K: SshKeys,
        C: LocalCrypt,
        N: SnapshotStore,
    {
        let locked = Locked::take(self.store, id)?;
        if !self
            .store
            .unfinished()
            .step("read the profiles being made")?
            .contains(id)
        {
            return Ok(false);
        }
        if self.store.load(id).step("load profile")?.is_some() {
            self.delete_locked(&locked, with.runtime, with.disks, with.keys, with.crypt, true)?;
        }
        self.store
            .set_unfinished(id, false)
            .step("forget the unfinished profile")?;
        Ok(true)
    }

    /// The local profile `id` as a stopped machine's should be, when it is
    /// stopped; `true` when its container was let go.
    fn settle_local<R, D, K, C, N>(
        &self,
        id: &ProfileId,
        with: &RecoverWith<'_, R, D, K, C, N>,
    ) -> Result<bool, AppError>
    where
        R: MachineRuntime,
        D: MachineDisks,
        K: SshKeys,
        C: LocalCrypt,
        N: SnapshotStore,
    {
        let locked = Locked::take(self.store, id)?;
        if let RuntimeStatus::Running { .. } = with.runtime.status(id).step("machine status")? {
            return Ok(false);
        }
        let profile = locked.load()?;
        let mounted = with.crypt.is_mounted(id);
        if profile.encrypted {
            with.snapshots
                .purge_stale_temp_dirs(id)
                .step("undo an interrupted snapshot step")?;
            if mounted {
                with.crypt.detach(id)?;
            }
            return Ok(mounted);
        }
        // Drop any leftover container from an interrupted encryption BEFORE
        // snapshot cleanup: otherwise `has_any_live_disk` sees `vault.sparsebundle`
        // as live and deletes `.pre-restore-backup-*` before the container is removed.
        let had_container = mounted || with.crypt.has_container(id);
        if had_container {
            drop_interrupted_container(id, with.crypt)?;
        }
        with.snapshots
            .purge_stale_temp_dirs(id)
            .step("undo an interrupted snapshot step")?;
        if !had_container {
            return Ok(false);
        }
        // The key it kept: no container is its own any more.
        if let Some(vault_id) = &profile.vault_id {
            let secrets = self.vault.get(vault_id).step("read the profile's secrets")?;
            if secrets.disk_key.is_some() {
                let kept = ProfileSecrets {
                    disk_key: None,
                    ..secrets
                };
                self.vault.set(vault_id, &kept).step("forget a stale disk key")?;
            }
        }
        Ok(mounted)
    }
}

#[cfg(test)]
#[path = "recover_tests.rs"]
mod tests;
