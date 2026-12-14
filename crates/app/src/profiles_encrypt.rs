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
    /// Non-fatal post-commit cleanup warnings (failed `disk.raw` or plaintext snapshot removal).
    pub warnings: Vec<String>,
}

impl<S: ProfileStore, H: HostInfo, V: SecretVault> ProfileService<'_, S, H, V> {
    /// Converts an existing stopped local profile to an AES-256 encrypted disk container in place.
    ///
    /// Crash-safety guarantees:
    /// - Serialized under the profile's lock against concurrent edits, starts, and deletes.
    /// - Preserves every existing secret in `ProfileSecrets` (API keys, proxy credentials, vault
    ///   entries, TOTP) when storing the new `DiskKey` and restores them cleanly on rollback.
    /// - Copies `disk.raw` sparsely into `<mnt>/data.img` (`0o600`), syncs, and detaches BEFORE
    ///   saving `profile.encrypted = true`.
    /// - Never touches `disk.raw` or plaintext snapshots on rollback; removes `disk.raw`,
    ///   pre-encryption plaintext snapshots, and stale snapshot temp dirs ONLY AFTER
    ///   `profile.encrypted = true` has been persisted.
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

        let vault_id = profile
            .vault_id
            .clone()
            .unwrap_or_else(|| VaultId::generate(&mut rand::rng()));

        let original_secrets = self.vault.get(&vault_id).step("read the profile's secrets")?;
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
                .step("copy disk into encrypted container");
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
            Ok((saved, copied)) => {
                // Only remove plaintext disk & snapshots after `profile.encrypted = true` is persisted.
                let mut warnings = Vec::new();
                if copied && let Err(err) = disks.remove_unencrypted_disk(id) {
                    warnings.push(format!("could not remove unencrypted disk for {id}: {err}"));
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
                Ok(EncryptProfileOutcome {
                    profile: saved,
                    warnings,
                })
            }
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

#[cfg(test)]
#[path = "profiles_encrypt_snapshot_tests.rs"]
mod snapshot_tests;
