//! In-place crash-safe AES-256 disk encryption for existing stopped local profiles.

use anclav_domain::{DiskKey, EncryptionError, Profile, ProfileId, VaultId};

use super::crypt::sparse_ceiling_gib;
use crate::error::{AppError, StepExt};
use crate::ports::{
    HostInfo, LocalCrypt, MachineDisks, MachineRuntime, ProfileStore, RuntimeStatus, SecretVault,
    SnapshotStore,
};
use crate::profiles::ProfileService;
use crate::stored::Locked;

/// Result of in-place AES-256 disk encryption for a local profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncryptProfileOutcome {
    /// Persisted profile (`encrypted == true`).
    pub profile: Profile,
    /// Non-fatal post-commit cleanup warnings (failed `disk.raw`, plaintext record, or snapshot removal).
    pub warnings: Vec<String>,
}

impl<S: ProfileStore, H: HostInfo, V: SecretVault> ProfileService<'_, S, H, V> {
    /// Converts an existing stopped local profile to an AES-256 encrypted disk container in place.
    ///
    /// Crash-safety guarantees:
    /// - Serialized under the profile's lock against concurrent edits, starts, and deletes.
    /// - Preserves every existing secret in `ProfileSecrets` (API keys, proxy credentials, vault
    ///   entries, TOTP) when storing the new `DiskKey` and restores them cleanly on rollback.
    /// - Copies `disk.raw` sparsely into `<mnt>/data.img` (`0o600`), syncs, copies the machine's
    ///   records (logs, journal, sync state) into `<mnt>/run` without deleting originals, and
    ///   detaches BEFORE saving `profile.encrypted = true`.
    /// - Never touches `disk.raw`, plaintext records, or plaintext snapshots on rollback; removes
    ///   `disk.raw`, plaintext records, pre-encryption plaintext snapshots, and stale snapshot
    ///   temp dirs ONLY AFTER `profile.encrypted = true` has been persisted.
    /// - Idempotent: returns `Ok` with no warnings and no side effects if already encrypted.
    pub fn encrypt_local_profile(
        &self,
        id: &ProfileId,
        runtime: &impl MachineRuntime,
        disks: &impl MachineDisks,
        crypt: &impl LocalCrypt,
        snapshots: &impl SnapshotStore,
    ) -> Result<EncryptProfileOutcome, AppError> {
        let locked = Locked::take(self.store, id)?;
        let profile = locked.load()?;
        if !profile.location.is_local() {
            return Err(AppError::Encryption(EncryptionError::LocalUnsupported));
        }
        if profile.encrypted {
            return Ok(EncryptProfileOutcome {
                profile,
                warnings: Vec::new(),
            });
        }
        if let RuntimeStatus::Running { .. } = runtime.status(id).step("machine status")? {
            return Err(AppError::Running(id.clone()));
        }
        crypt.available()?;
        // Once the new container exists, snapshot cleanup treats it as a live
        // disk and can discard the only copy of the old one. Also refuses profiles
        // with unapplied `pending-data.tar.gz` so plaintext `$HOME` data is never
        // stranded outside the encrypted container.
        snapshots
            .recover_before_encryption(id)
            .step("recover the disk before encryption")?;

        // A container of a profile not encrypted yet is what an encryption cut
        // short (Ctrl+C, a quit, a crash) left, maybe still attached with part
        // of the disk: this run starts over from the plain disk, which that
        // run never touched.
        drop_interrupted_container(id, crypt)?;

        // Kept with the profile before any key is: a run cut short leaves its
        // key where the next run finds (and replaces) it, never an orphan.
        let vault_id = if let Some(kept) = &profile.vault_id {
            kept.clone()
        } else {
            let made = VaultId::generate(&mut rand::rng());
            locked.update(|p| {
                p.vault_id = Some(made.clone());
                Ok(())
            })?;
            made
        };

        let mut original_secrets = self.vault.get(&vault_id).step("read the profile's secrets")?;
        // A plain profile has no disk key: one there is an interrupted run's.
        original_secrets.disk_key = None;
        let key = DiskKey::generate(&mut rand::rng());
        let mut next_secrets = original_secrets.clone();
        next_secrets.disk_key = Some(key.clone());
        self.vault
            .set(&vault_id, &next_secrets)
            .step("keep the profile's encryption key")?;

        let ceiling_gib = sparse_ceiling_gib(profile.resources.disk_mib, self.host.limits().max_disk_mib);
        let mut created = false;
        let migrated: Result<(Profile, bool), AppError> = (|| {
            crypt.create(id, &key, ceiling_gib)?;
            created = true;
            let mnt = crypt.mount(id, &key)?;
            let copy_res = disks
                .copy_to_encrypted_dir(id, &mnt)
                .step("copy disk into encrypted container")
                .and_then(|copied| {
                    // Copy records pre-commit without deleting plaintext originals (W21-04).
                    let records = mnt.join(crate::ports::RECORDS_IN_CONTAINER);
                    runtime
                        .copy_records(id, &records)
                        .step("copy the machine's records into the container")?;
                    Ok(copied)
                });
            let detach_res = crypt.detach(id);
            let copied = copy_res?;
            detach_res?;
            let (saved, ()) = locked.update(|p| {
                p.vault_id = Some(vault_id.clone());
                p.encrypted = true;
                Ok(())
            })?;
            Ok((saved, copied))
        })();

        match migrated {
            Ok((saved, copied)) => Ok(EncryptProfileOutcome {
                profile: saved,
                warnings: cleanup_plaintext_after_encrypt(id, copied, runtime, disks, snapshots),
            }),
            Err(err) => {
                if created && crypt.detach(id).is_ok() {
                    let _ = crypt.remove_container(id);
                }
                let _ = self.vault.set(&vault_id, &original_secrets);
                Err(err)
            }
        }
    }
}

fn cleanup_plaintext_after_encrypt(
    id: &ProfileId,
    copied: bool,
    runtime: &impl MachineRuntime,
    disks: &impl MachineDisks,
    snapshots: &impl SnapshotStore,
) -> Vec<String> {
    // Only remove plaintext disk, records, and snapshots after `encrypted = true` is persisted.
    let mut warnings = Vec::new();
    if copied && let Err(err) = disks.remove_unencrypted_disk(id) {
        warnings.push(format!("could not remove unencrypted disk for {id}: {err}"));
    }
    if let Err(err) = runtime.remove_unencrypted_records(id) {
        warnings.push(format!("could not remove unencrypted records for {id}: {err}"));
    }
    match snapshots.list(id) {
        Ok(items) => {
            for meta in items.into_iter().filter(|m| !m.encrypted) {
                if let Err(err) = snapshots.delete(id, &meta.id) {
                    warnings.push(format!(
                        "could not remove unencrypted snapshot {} for {id}: {err}",
                        meta.id
                    ));
                }
            }
        }
        Err(err) => {
            warnings.push(format!("could not list unencrypted snapshots for {id}: {err}"));
        }
    }
    if let Err(err) = snapshots.purge_stale_temp_dirs(id) {
        warnings.push(format!(
            "could not clean up stale snapshot directories for {id}: {err}"
        ));
    }
    warnings
}

#[cfg(test)]
#[path = "profiles_encrypt_records_tests.rs"]
mod records_tests;
#[cfg(test)]
#[path = "profiles_encrypt_snapshot_tests.rs"]
mod snapshot_tests;

/// Detaches and removes the container an interrupted encryption of profile `id`
/// (not encrypted, so no container is its own) left; nothing when there is none.
pub(crate) fn drop_interrupted_container(id: &ProfileId, crypt: &impl LocalCrypt) -> Result<(), AppError> {
    let mounted = crypt.is_mounted(id);
    if mounted {
        crypt.detach(id)?;
    }
    if mounted || crypt.has_container(id) {
        crypt.remove_container(id)?;
    }
    Ok(())
}
