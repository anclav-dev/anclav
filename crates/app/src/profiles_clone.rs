//! Profile metadata updates (`notes` and `tags`) and 1-click local profile cloning
//! (instant APFS `CoW` for unencrypted profiles, fresh AES-256 container + sparse copy
//! for encrypted profiles, always with a 100% independent device/SSH/vault identity).

use std::collections::{BTreeMap, BTreeSet};

use anclav_domain::{
    Device, DiskKey, EntryOverride, ExitPin, HostBuildMode, Location, PROFILE_NAME_MAX, Profile, ProfileId,
    ProfileSecrets, PublicExit, VaultId, normalize_notes, normalize_tags,
};

use super::crypt::{local_disk_key, sparse_ceiling_gib};
use super::{ProfileService, changed};
use crate::error::{AppError, StepExt};
use crate::ports::{
    HostInfo, LocalCrypt, MachineDisks, MachineRuntime, ProfileLock, ProfileStore, RuntimeStatus, SecretVault,
};
use crate::stored::Locked;

/// Maximum suffix attempts when picking a non-colliding default clone name.
const MAX_COPY_SUFFIX: usize = 999;

/// Picks the first unused default name for a clone: `"{base} copy"`, `"{base} copy 2"`, …
/// respecting [`PROFILE_NAME_MAX`].
fn default_clone_name(src_name: &str, existing: &[Profile]) -> String {
    let taken = |cand: &str| existing.iter().any(|p| p.name.eq_ignore_ascii_case(cand));
    let build = |suffix: &str| -> String {
        let max_base = PROFILE_NAME_MAX.saturating_sub(suffix.chars().count());
        let base: String = src_name.trim().chars().take(max_base).collect();
        format!("{}{suffix}", base.trim_end())
    };
    let first = build(" copy");
    if !taken(&first) {
        return first;
    }
    for n in 2..=MAX_COPY_SUFFIX {
        let cand = build(&format!(" copy {n}"));
        if !taken(&cand) {
            return cand;
        }
    }
    first
}

/// Copies public exit config without inline vault credentials so the clone never
/// silently inherits secrets or fails to boot with `SecretMissing`.
fn clone_public_exit(exit: &PublicExit) -> PublicExit {
    match exit {
        PublicExit::None | PublicExit::WireGuard(_) | PublicExit::Ssh(_) => PublicExit::None,
        PublicExit::System => PublicExit::System,
        PublicExit::Tor(cfg) => PublicExit::Tor(cfg.clone()),
        PublicExit::Saved { id } => PublicExit::Saved { id: id.clone() },
        PublicExit::Http(p) => {
            let mut clean = p.clone();
            clean.user = None;
            PublicExit::Http(clean)
        }
        PublicExit::Socks5(p) => {
            let mut clean = p.clone();
            clean.user = None;
            PublicExit::Socks5(clean)
        }
    }
}

/// Copies entry override when it holds no inline profile secrets.
fn clone_entry(entry: &EntryOverride) -> EntryOverride {
    if entry.has_secrets() {
        EntryOverride::Inherit
    } else {
        entry.clone()
    }
}

/// Builds the cloned profile record with a fresh device identity, renewed browser
/// fingerprint seed, fresh vault id, and zero copied inline vault secrets. The
/// harnesses' other accounts only with `accounts` (ADR 0037): without them the
/// copy's first start removes their folders from its disk.
fn build_cloned_profile(
    src: &Profile,
    id: ProfileId,
    name: String,
    vault_id: VaultId,
    host_user: &str,
    accounts: bool,
) -> Profile {
    let mut rng = rand::rng();
    let exit = clone_public_exit(&src.exit);
    let entry = clone_entry(&src.entry);
    let exit_pin = if matches!(exit, PublicExit::None) {
        ExitPin::Off
    } else {
        src.exit_pin.clone()
    };
    let browser = src
        .browser
        .as_ref()
        .map(|b| b.renewed_for(src.resources.cores, &mut rng));
    Profile {
        id,
        name,
        device: src.device.renewed(&mut rng, host_user),
        resources: src.resources,
        device_revision: src.device_revision.saturating_add(1).max(1),
        exit,
        entry,
        exit_pin,
        projects: Vec::new(),
        presets: src.presets.clone(),
        browser,
        components: src.components.clone(),
        vault_id: Some(vault_id),
        harnesses: src.harnesses.clone(),
        signs_in: src.signs_in.clone(),
        accounts: if accounts {
            src.accounts.clone()
        } else {
            BTreeMap::new()
        },
        forget_other_accounts: !accounts || src.forget_other_accounts,
        providers: BTreeSet::new(),
        endpoints: src.endpoints.clone(),
        endpoint_keys: BTreeSet::new(),
        claude_code_endpoint: src.claude_code_endpoint.clone(),
        variables: BTreeSet::new(),
        location: Location::Local,
        runtime_mode: anclav_domain::ServerMode::MicroVm,
        encrypted: src.encrypted,
        journal: src.journal,
        folder: src.folder.clone(),
        icon: src.icon,
        color: src.color,
        host_build_mode: HostBuildMode::Off,
        persona_enabled: src.persona_enabled,
        agents_enabled: src.agents_enabled,
        vault_enabled: src.vault_enabled,
        pinned_ports: src.pinned_ports.clone(),
        ephemeral: false,
        ephemeral_expires_at: None,
        notes: src.notes.clone(),
        tags: src.tags.clone(),
        keep_awake: false,
    }
}

/// Tracks resources created during `clone_local_profile` so any failure rolls back cleanly.
#[expect(
    clippy::struct_excessive_bools,
    reason = "tracks independent rollback cleanup steps"
)]
struct CloneRollback {
    profile_created: bool,
    vault_written: bool,
    dst_container_created: bool,
    dst_mounted: bool,
    src_mounted_by_us: bool,
}

impl CloneRollback {
    const fn new() -> Self {
        Self {
            profile_created: false,
            vault_written: false,
            dst_container_created: false,
            dst_mounted: false,
            src_mounted_by_us: false,
        }
    }
}

impl<S: ProfileStore, H: HostInfo, V: SecretVault> ProfileService<'_, S, H, V> {
    /// Updates a profile's optional `notes` and `tags` atomically under its lock.
    pub fn set_notes_and_tags(
        &self,
        id: &ProfileId,
        notes: Option<&str>,
        tags: &[String],
    ) -> Result<Profile, AppError> {
        let notes = normalize_notes(notes)?;
        let tags = normalize_tags(tags)?;
        let locked = Locked::take(self.store, id)?;
        changed(locked.update(|profile| {
            profile.notes = notes;
            profile.tags = tags;
            Ok(())
        }))
    }

    /// Another machine for whatever saw `device` (`Device::renewed`), its user
    /// never this computer's login name.
    pub fn renewed(&self, device: &Device, rng: &mut impl rand::Rng) -> Device {
        device.renewed(rng, &self.host.login_name())
    }

    /// Clones a stopped local profile with an APFS `CoW` disk copy (unencrypted) or a
    /// brand-new AES-256 container + sparse disk copy (encrypted), always generating
    /// a fresh `ProfileId`, `VaultId`, `Device`, browser fingerprint seed, and SSH keys
    /// (on first boot) while never copying Vault passwords, TOTP, or API keys.
    pub fn clone_local_profile(
        &self,
        src_id: &ProfileId,
        name: Option<&str>,
        runtime: &impl MachineRuntime,
        disks: &impl MachineDisks,
        crypt: &impl LocalCrypt,
    ) -> Result<Profile, AppError> {
        self.clone_with_accounts(src_id, name, false, runtime, disks, crypt)
    }

    /// [`Self::clone_local_profile`], with the harnesses' other accounts when
    /// `accounts` (ADR 0037).
    pub fn clone_with_accounts(
        &self,
        src_id: &ProfileId,
        name: Option<&str>,
        accounts: bool,
        runtime: &impl MachineRuntime,
        disks: &impl MachineDisks,
        crypt: &impl LocalCrypt,
    ) -> Result<Profile, AppError> {
        let locked = Locked::take(self.store, src_id)?;
        let src = locked.load()?;
        if !src.location.is_local() {
            return Err(AppError::OnServer(src_id.clone()));
        }
        if let RuntimeStatus::Running { .. } = runtime.status(src_id).step("machine status")? {
            return Err(AppError::Running(src_id.clone()));
        }
        let src_disk_key = if src.encrypted {
            crypt.available()?;
            Some(local_disk_key(self.vault, &src)?)
        } else {
            None
        };

        let target_name = match name.map(str::trim).filter(|n| !n.is_empty()) {
            Some(explicit) => explicit.to_owned(),
            None => default_clone_name(&src.name, &self.list()?),
        };
        let mut lost: Vec<ProfileId> = Vec::new();
        let (name_now, clone_id) = self.free_name_and_id(&target_name, &lost)?;
        let clone_vault_id = VaultId::generate(&mut rand::rng());
        let host_user = self.host.login_name();
        let mut clone = build_cloned_profile(
            &src,
            clone_id,
            name_now,
            clone_vault_id.clone(),
            &host_user,
            accounts,
        );

        let mut state = CloneRollback::new();
        let mut clone_lock: Option<ProfileLock> = None;
        let result: Result<Profile, AppError> = (|| {
            let clone_disk_key = if src.encrypted {
                let key = DiskKey::generate(&mut rand::rng());
                let secrets = ProfileSecrets {
                    disk_key: Some(key.clone()),
                    ..ProfileSecrets::default()
                };
                self.vault
                    .set(&clone_vault_id, &secrets)
                    .step("keep the cloned profile's encryption key")?;
                state.vault_written = true;
                Some(key)
            } else {
                None
            };

            loop {
                let lock = self.store.lock(&clone.id).step("lock cloned profile")?;
                // Marked before it exists and until its disk is whole: a crash
                // midway leaves a mark, and the clone is removed, never started
                // on a fresh empty disk.
                self.store
                    .set_unfinished(&clone.id, true)
                    .step("mark the clone as being made")?;
                if self.store.create(&clone).step("save cloned profile")? {
                    clone_lock = Some(lock);
                    break;
                }
                self.store
                    .set_unfinished(&clone.id, false)
                    .step("unmark a clone not made")?;
                drop(lock);
                lost.push(clone.id.clone());
                (clone.name, clone.id) = self.free_name_and_id(&target_name, &lost)?;
            }
            state.profile_created = true;

            if let (Some(src_key), Some(dst_key)) = (src_disk_key.as_ref(), clone_disk_key.as_ref()) {
                self.clone_encrypted_disk(&src, &clone, src_key, dst_key, disks, crypt, &mut state)?;
            } else {
                // Copies `disk.raw` and any unapplied `pending-data.tar.gz` (`0o600`).
                disks.clone_disk(&src.id, &clone.id).step("clone disk")?;
            }

            if let Ok(perms) = self.store.harness_permissions(&src.id) {
                let _ = self.store.set_harness_permissions(&clone.id, &perms);
            }
            self.store
                .set_unfinished(&clone.id, false)
                .step("mark the clone as whole")?;
            Ok(clone.clone())
        })();

        if let Err(err) = result {
            self.rollback_clone(&src.id, &clone.id, &clone_vault_id, disks, crypt, &state);
            drop(clone_lock);
            return Err(err);
        }
        drop(clone_lock);
        result
    }

    #[expect(clippy::too_many_arguments, reason = "encrypted disk clone helper")]
    fn clone_encrypted_disk(
        &self,
        src: &Profile,
        clone: &Profile,
        src_key: &DiskKey,
        dst_key: &DiskKey,
        disks: &impl MachineDisks,
        crypt: &impl LocalCrypt,
        state: &mut CloneRollback,
    ) -> Result<(), AppError> {
        let ceiling_gib = sparse_ceiling_gib(clone.resources.disk_mib, self.host.limits().max_disk_mib);
        crypt.create(&clone.id, dst_key, ceiling_gib)?;
        state.dst_container_created = true;

        let src_was_mounted = crypt.is_mounted(&src.id);
        let src_mnt = crypt.mount(&src.id, src_key)?;
        state.src_mounted_by_us = !src_was_mounted;

        let dst_mnt = crypt.mount(&clone.id, dst_key)?;
        state.dst_mounted = true;

        let copy_res = disks
            .copy_encrypted_disk(&src_mnt, &clone.id, &dst_mnt)
            .step("clone encrypted disk");

        let dst_detach = crypt.detach(&clone.id);
        if dst_detach.is_ok() {
            state.dst_mounted = false;
        }
        let src_detach = if state.src_mounted_by_us {
            let res = crypt.detach(&src.id);
            if res.is_ok() {
                state.src_mounted_by_us = false;
            }
            res
        } else {
            Ok(())
        };

        copy_res?;
        dst_detach?;
        src_detach?;
        Ok(())
    }

    fn rollback_clone(
        &self,
        src_id: &ProfileId,
        clone_id: &ProfileId,
        clone_vault_id: &VaultId,
        disks: &impl MachineDisks,
        crypt: &impl LocalCrypt,
        state: &CloneRollback,
    ) {
        if state.dst_mounted {
            let _ = crypt.detach(clone_id);
        }
        if state.src_mounted_by_us {
            let _ = crypt.detach(src_id);
        }
        let dst_mounted = crypt.is_mounted(clone_id);
        if state.dst_container_created && !dst_mounted {
            let _ = crypt.remove_container(clone_id);
        }
        if state.profile_created && !dst_mounted {
            let _ = disks.delete(clone_id);
            let _ = self.store.delete(clone_id);
        }
        // A clone left in place (its container would not let go) keeps its mark.
        if !state.profile_created || !dst_mounted {
            let _ = self.store.set_unfinished(clone_id, false);
        }
        if state.vault_written && (!state.dst_container_created || !dst_mounted) {
            let _ = self.vault.set(clone_vault_id, &ProfileSecrets::default());
        }
    }
}
