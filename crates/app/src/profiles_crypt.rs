//! Local encrypted profile creation, deletion, and vault key lookup.

use anclav_domain::{
    Device, DiskKey, EncryptionError, FolderId, Location, Profile, ProfileId, ProfileSecrets, Resources,
    VaultId,
};

use super::resources::{NewProfileOptions, new_profile};
use crate::error::{AppError, StepExt};
use crate::ports::{
    HostInfo, LocalCrypt, MachineDisks, MachineRuntime, ProfileStore, RuntimeStatus, SecretVault, SshKeys,
};
use crate::profiles::ProfileService;
use crate::server_claims::server_taken;
use crate::stored::Locked;

const MIB_PER_GIB: u32 = 1024;
/// Minimum virtual ceiling for a sparsebundle container (only written blocks use host disk).
const MIN_SPARSEBUNDLE_CEILING_GIB: u32 = 64;
/// Extra headroom above the configured disk size (in GiB) for APFS filesystem metadata.
const CONTAINER_HEADROOM_GIB: u32 = 16;

/// Virtual size ceiling for a local sparsebundle: matches the host volume's
/// `max_disk_mib` (and at least `disk_gib + 16` GiB / 64 GiB) so later disk growth
/// in Resources never hits `ENOSPC`. APFS sparsebundles allocate bands on write only.
pub(crate) fn sparse_ceiling_gib(disk_mib: u32, max_disk_mib: u32) -> u32 {
    let min_for_disk = disk_mib
        .div_ceil(MIB_PER_GIB)
        .saturating_add(CONTAINER_HEADROOM_GIB);
    let host_max_gib = max_disk_mib.div_ceil(MIB_PER_GIB);
    host_max_gib.max(min_for_disk).max(MIN_SPARSEBUNDLE_CEILING_GIB)
}

/// Loads the `DiskKey` for a local encrypted profile, failing closed if absent.
pub(crate) fn local_disk_key(vault: &impl SecretVault, profile: &Profile) -> Result<DiskKey, AppError> {
    let vault_id = profile
        .vault_id
        .as_ref()
        .ok_or_else(|| AppError::Encryption(EncryptionError::MissingKey(profile.id.to_string())))?;
    let secrets = vault.get(vault_id).step("read the profile's encryption key")?;
    secrets
        .disk_key
        .ok_or_else(|| AppError::Encryption(EncryptionError::MissingKey(profile.id.to_string())))
}

impl<S: ProfileStore, H: HostInfo, V: SecretVault> ProfileService<'_, S, H, V> {
    #[expect(clippy::too_many_arguments, reason = "internal profile creation helper")]
    pub(crate) fn create_inner_with_key(
        &self,
        name: &str,
        device: Device,
        resources: Resources,
        location: Location,
        folder: Option<FolderId>,
        encrypted: bool,
        options: NewProfileOptions,
    ) -> Result<(Profile, Option<DiskKey>), AppError> {
        device.validate()?;
        resources.validate(self.host.limits())?;
        // Ids another creation took while this one looked: it never writes
        // over one, it takes the next.
        let mut lost: Vec<ProfileId> = Vec::new();
        let (name_now, id) = self.free_name_and_id(name, &lost)?;
        let vault_id = VaultId::generate(&mut rand::rng());
        let disk_key = if encrypted {
            let key = DiskKey::generate(&mut rand::rng());
            let secrets = ProfileSecrets {
                disk_key: Some(key.clone()),
                ..ProfileSecrets::default()
            };
            self.vault
                .set(&vault_id, &secrets)
                .step("keep the profile's encryption key")?;
            Some(key)
        } else {
            None
        };
        let mut profile = new_profile(
            id,
            name_now,
            device,
            resources,
            vault_id.clone(),
            location,
            encrypted,
            folder,
            options,
        );
        let saved: Result<(), AppError> = (|| {
            // A server's «1 VPS = 1 profile» is checked again where the profile
            // is made, under the claims' lock: another creation on the same
            // server may have passed its placement check at the same moment.
            let _claiming = match &profile.location {
                Location::Server(server) => {
                    let claiming = self
                        .store
                        .claims_lock()
                        .step("wait for other profiles' changes")?;
                    let profiles = self.store.list().step("read the profiles")?;
                    if let Some(existing) = server_taken(&profiles, server, profile.is_direct_host()) {
                        return Err(AppError::ServerDirectHostLimit {
                            server: server.to_string(),
                            existing: existing.name.clone(),
                        });
                    }
                    Some(claiming)
                }
                Location::Local => None,
            };
            while !self.store.create(&profile).step("save profile")? {
                lost.push(profile.id.clone());
                (profile.name, profile.id) = self.free_name_and_id(name, &lost)?;
            }
            Ok(())
        })();
        if let Err(err) = saved {
            if encrypted {
                let _ = self.vault.set(&vault_id, &ProfileSecrets::default());
            }
            return Err(err);
        }
        Ok((profile, disk_key))
    }

    /// Creates an encrypted local profile (`Location::Local`) backed by `crypt`:
    /// verifies availability, stores a 32-byte random `DiskKey` in the secret vault,
    /// saves the profile, creates `vault.sparsebundle`, and rolls back on any failure.
    pub fn create_local_encrypted(
        &self,
        name: &str,
        device: Device,
        resources: Resources,
        folder: Option<FolderId>,
        crypt: &impl LocalCrypt,
    ) -> Result<Profile, AppError> {
        self.create_local_encrypted_with_persona(name, device, resources, folder, false, crypt)
    }

    /// As [`Self::create_local_encrypted`], opting in or out of the isolated device-identity module.
    pub fn create_local_encrypted_with_persona(
        &self,
        name: &str,
        device: Device,
        resources: Resources,
        folder: Option<FolderId>,
        persona_enabled: bool,
        crypt: &impl LocalCrypt,
    ) -> Result<Profile, AppError> {
        self.create_local_encrypted_with_options(
            name,
            device,
            resources,
            folder,
            NewProfileOptions {
                persona_enabled,
                ..NewProfileOptions::default()
            },
            crypt,
        )
    }

    /// As [`Self::create_local_encrypted`], setting optional module flags on creation.
    pub fn create_local_encrypted_with_options(
        &self,
        name: &str,
        device: Device,
        resources: Resources,
        folder: Option<FolderId>,
        options: NewProfileOptions,
        crypt: &impl LocalCrypt,
    ) -> Result<Profile, AppError> {
        crypt.available()?;
        let (profile, disk_key) =
            self.create_inner_with_key(name, device, resources, Location::Local, folder, true, options)?;
        let Some(key) = disk_key else {
            return Err(AppError::Encryption(EncryptionError::MissingKey(
                profile.id.to_string(),
            )));
        };
        let ceiling_gib = sparse_ceiling_gib(profile.resources.disk_mib, self.host.limits().max_disk_mib);
        if let Err(err) = crypt.create(&profile.id, &key, ceiling_gib) {
            let _ = crypt.detach(&profile.id);
            let _ = self.store.delete(&profile.id);
            if let Some(vid) = &profile.vault_id {
                let _ = self.vault.set(vid, &ProfileSecrets::default());
            }
            return Err(err);
        }
        Ok(profile)
    }

    /// Removes the profile with its encrypted container (if local), disk, keys, and secrets.
    /// Detaches any mounted local encrypted container before deleting files.
    pub fn delete_with_crypt(
        &self,
        id: &ProfileId,
        runtime: &impl MachineRuntime,
        disks: &impl MachineDisks,
        keys: &impl SshKeys,
        crypt: &impl LocalCrypt,
        force: bool,
    ) -> Result<(), AppError> {
        // No change may be saved into the folder while it goes.
        let locked = Locked::take(self.store, id)?;
        self.delete_locked(&locked, runtime, disks, keys, crypt, force)
    }

    /// [`Self::delete_with_crypt`] with the profile's lock held already.
    pub(crate) fn delete_locked(
        &self,
        locked: &Locked<'_, S>,
        runtime: &impl MachineRuntime,
        disks: &impl MachineDisks,
        keys: &impl SshKeys,
        crypt: &impl LocalCrypt,
        force: bool,
    ) -> Result<(), AppError> {
        let id = locked.id();
        if let RuntimeStatus::Running { .. } = runtime.status(id).step("machine status")? {
            return Err(AppError::Running(id.clone()));
        }
        let unsynced = match runtime.unsynced_projects(id) {
            Ok(names) => names,
            // Unknown is not "all synced" (W21-04 keeps the state in the container).
            Err(e) if e.is::<crate::error::SyncStateSealed>() && !force => {
                return Err(AppError::UnsyncedUnknown(id.clone()));
            }
            Err(e) if e.is::<crate::error::SyncStateSealed>() => Vec::new(),
            Err(e) => return Err(AppError::at("read the projects' sync", e)),
        };
        if !force && !unsynced.is_empty() {
            return Err(AppError::Unsynced(id.clone(), unsynced));
        }
        let profile = locked.load()?;
        // The secret store is asked first, while nothing is gone yet: one that
        // cannot be reached refuses the delete, unless it is forced.
        if let Some(key) = &profile.vault_id
            && !force
        {
            self.vault.get(key).step("read the profile's secrets")?;
        }
        if profile.location.is_local() && (profile.encrypted || crypt.is_mounted(id)) {
            crypt.detach(id)?;
        }
        if profile.location.is_local() && !profile.encrypted && crypt.has_container(id) {
            crypt.remove_container(id)?;
        }
        runtime.remove(id).step("remove the machine's run files")?;
        disks.delete(id).step("delete disk")?;
        keys.delete(id).step("delete keys")?;
        // The record goes with its disk: never a profile left without one.
        self.store.delete(id).step("delete profile")?;
        if let Some(key) = profile.vault_id {
            let forgotten = self.vault.set(&key, &ProfileSecrets::default());
            // Forced: best effort; what stays is an orphan `anclav doctor --yes` removes.
            if !force {
                forgotten.step("forget the profile's secrets (the profile is deleted; `anclav doctor --yes` removes them)")?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "profiles_crypt_tests.rs"]
mod tests;
