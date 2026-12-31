//! Encrypted single-file profile export & import (`.anclav` bundle) use cases.

use std::path::Path;

use anclav_domain::{
    BundleDiskMode, BundleExportInfo, BundleExportOptions, BundleExportReport, BundleImportOptions,
    BundleManifest, ExitSecrets, PortableProfile, Profile, ProfileId, ProfileSecrets, PublicExit, VaultId,
    count_portable_secrets, exit_preview, module_labels, profile_name, validate_bundle_passphrase,
    validate_unlock_passphrase,
};

#[path = "bundle_ports.rs"]
mod bundle_ports;
#[path = "bundle_userdata.rs"]
mod userdata;
pub use bundle_ports::{
    DiskFileInfo, GuestUserData, ProfileBundlePort, StagedDisk, StagedUserData, UnpackedBundle,
    WriteBundleRequest,
};

use crate::error::{AppError, StepExt};
use crate::ports::{
    HostInfo, MachineRuntime, ProfileStore, ProxyStore, ProxyVault, SecretVault,
};
use crate::stored::{Locked, kept, load, resolve_public_exit};

/// Use cases for exporting, inspecting, and importing encrypted `.anclav` profile bundles.
#[derive(Debug)]
pub struct ProfileBundleService<'a, S, H, V, R, P, B> {
    pub profiles: &'a S,
    pub host: &'a H,
    pub vault: &'a V,
    pub runtime: &'a R,
    pub proxies: &'a P,
    pub bundles: &'a B,
}

impl<S, H, V, R, P, B> ProfileBundleService<'_, S, H, V, R, P, B>
where
    S: ProfileStore,
    H: HostInfo,
    V: SecretVault + ProxyVault,
    R: MachineRuntime,
    P: ProxyStore,
    B: ProfileBundlePort,
{
    /// Pre-export summary for `id` (disk presence/size, whether credentials exist, locality).
    pub fn export_info(&self, id: &ProfileId) -> Result<BundleExportInfo, AppError> {
        let profile = load(self.profiles, id)?;
        let is_local = profile.location.is_local();
        let disk = if is_local && !profile.encrypted {
            self.bundles.disk_info(id).step("inspect the profile's disk")?
        } else {
            None
        };
        let resolved_exit = resolve_public_exit(&profile.exit, self.proxies)?;
        let vault_has_entries = profile
            .vault_id
            .as_ref()
            .is_some_and(|key| SecretVault::get(self.vault, key).is_ok_and(|s| !s.vault.is_empty()));
        let has_secrets = resolved_exit.has_secrets()
            || profile.entry.has_secrets()
            || !profile.providers.is_empty()
            || !profile.endpoint_keys.is_empty()
            || !profile.variables.is_empty()
            || vault_has_entries;
        let status = self.runtime.status(id).step("machine status")?;
        let browser_running = userdata::is_browser_running(&status);
        let has_pending = self.bundles.has_pending_user_data(id);
        let user_data_available = userdata::user_data_available(&profile, &status, disk.is_some(), has_pending);
        Ok(BundleExportInfo {
            is_local,
            encrypted: profile.encrypted,
            disk_exists: disk.is_some(),
            disk_allocated_bytes: disk.map_or(0, |d| d.allocated_bytes),
            disk_logical_bytes: disk.map_or(0, |d| d.logical_bytes),
            disk_arch: userdata::host_arch().to_owned(),
            user_data_available,
            browser_running,
            has_secrets,
        })
    }

    /// Exports `id` to an encrypted `.anclav` file at `out_path`.
    pub fn export(
        &self,
        id: &ProfileId,
        out_path: &Path,
        passphrase: &str,
        options: BundleExportOptions,
        app_version: &str,
    ) -> Result<BundleExportReport, AppError> {
        self.export_with_guest_data(id, out_path, passphrase, options, app_version, None)
    }

    /// Like [`Self::export`], providing a live [`GuestUserData`] adapter for running-VM user-data exports.
    pub fn export_with_guest_data(
        &self,
        id: &ProfileId,
        out_path: &Path,
        passphrase: &str,
        options: BundleExportOptions,
        app_version: &str,
        guest_data: Option<&dyn GuestUserData>,
    ) -> Result<BundleExportReport, AppError> {
        validate_bundle_passphrase(passphrase)?;
        // Hold the profile lock so neither config nor disk mutates mid-export.
        let locked = Locked::take(self.profiles, id)?;
        let profile = locked.load()?;

        let mut disk = None;
        let mut staged_user_data = None;
        match options.disk_mode {
            BundleDiskMode::None => {}
            BundleDiskMode::FullDisk => {
                disk = Some(userdata::collect_full_disk(self.bundles, self.runtime, &profile)?);
            }
            BundleDiskMode::UserData => {
                let status = self.runtime.status(id).step("machine status")?;
                staged_user_data = Some(userdata::collect_user_data(
                    self.bundles,
                    &profile,
                    &status,
                    guest_data,
                )?);
            }
        }

        let (resolved_exit, mut secrets) = self.collect_export_state(&profile, options.include_secrets)?;
        let includes_disk = disk.is_some();
        let includes_user_data = staged_user_data.is_some();
        let effective_mode = options.disk_mode;
        let harness_permissions = self
            .profiles
            .harness_permissions(id)
            .step("load harness permissions")?;
        let mut portable = PortableProfile::from_profile_with_mode(
            &profile,
            resolved_exit,
            options.include_secrets,
            effective_mode,
        )
        .with_harness_permissions(harness_permissions);
        userdata::normalize_portable_user(&mut portable, &self.host.login_name());
        // The disk or portable `$HOME` carries every account's folder (ADR 0037).
        if includes_disk || includes_user_data {
            portable = portable.with_accounts(&profile);
        }
        if let Some(s) = secrets.as_mut() {
            userdata::prune_export_secrets(s, &portable);
        }
        let (exit_kind, exit_endpoint) = exit_preview(&portable.exit);
        let secret_count = secrets.as_ref().map_or(0, count_portable_secrets);
        let manifest = BundleManifest {
            format_version: userdata::export_version(effective_mode, disk, options.legacy_format),
            exported_at_unix: self.bundles.now_unix(),
            app_version: app_version.to_owned(),
            profile_name: portable.name.clone(),
            resources: portable.resources,
            exit_kind,
            exit_endpoint,
            modules: module_labels(&portable),
            includes_secrets: options.include_secrets && secret_count > 0,
            secret_count,
            includes_disk,
            disk_logical_bytes: disk.map_or(0, |d| d.logical_bytes),
            disk_allocated_bytes: disk.map_or(0, |d| d.allocated_bytes),
            disk_arch: includes_disk.then(|| userdata::host_arch().to_owned()),
            includes_user_data,
            user_data_bytes: staged_user_data.as_ref().map_or(0, StagedUserData::uncompressed_bytes),
        };
        let output_bytes = self
            .bundles
            .write_bundle(WriteBundleRequest {
                profile_id: id,
                out_path,
                passphrase,
                manifest: &manifest,
                profile: &portable,
                secrets: secrets.as_ref().filter(|s| !s.is_empty()),
                include_disk: includes_disk,
                user_data_path: staged_user_data.as_ref().and_then(StagedUserData::path),
            })
            .step("write the profile bundle")?;
        Ok(BundleExportReport {
            manifest,
            output_bytes,
        })
    }

    /// Decrypts only the manifest of `in_path` for fast preview before importing.
    pub fn inspect(&self, in_path: &Path, passphrase: &str) -> Result<BundleManifest, AppError> {
        validate_unlock_passphrase(passphrase)?;
        self.bundles
            .inspect_bundle(in_path, passphrase)
            .step("inspect the profile bundle")
    }

    /// Decrypts, verifies, and imports `in_path` as a brand-new local profile with a fresh ID.
    /// Rollback-safe: failed decryption or commit creates zero partial profile dirs or vault items.
    pub fn import(
        &self,
        in_path: &Path,
        passphrase: &str,
        options: &BundleImportOptions,
    ) -> Result<(Profile, BundleManifest), AppError> {
        validate_unlock_passphrase(passphrase)?;
        let unpacked = self
            .bundles
            .unpack_bundle(in_path, passphrase, options.disk_limit())
            .step("unpack the profile bundle")?;
        userdata::check_disk_arch(
            unpacked.manifest.includes_disk,
            unpacked.manifest.disk_arch.as_deref(),
        )?;
        unpacked.profile.device.validate()?;
        // An imported profile is a machine of its own, never a Direct VPS one.
        unpacked.profile.device.validate_user(false)?;

        let mut lost: Vec<ProfileId> = Vec::new();
        let (chosen_name, initial_id) =
            self.pick_import_name_and_id(&unpacked.profile.name, options.name_override.as_deref(), &lost)?;

        let vault_id = VaultId::generate(&mut rand::rng());
        let actual_disk_bytes = unpacked.disk.as_ref().map(StagedDisk::logical_bytes);
        let includes_user_data = unpacked.user_data.is_some();
        let imported_permissions = unpacked.profile.harness_permissions.clone();
        let (mut profile, reconciled_secrets) = unpacked.profile.into_profile_with_user_data(
            unpacked.secrets,
            initial_id,
            chosen_name,
            Some(vault_id.clone()),
            self.host.limits(),
            actual_disk_bytes,
            includes_user_data,
        )?;

        let has_secrets = !reconciled_secrets.is_empty();
        if has_secrets {
            SecretVault::set(self.vault, &vault_id, &reconciled_secrets)
                .step("keep the imported profile's secrets")?;
        }

        let created: Result<(), AppError> = (|| {
            while !self.profiles.create(&profile).step("save imported profile")? {
                lost.push(profile.id.clone());
                let (next_name, next_id) =
                    self.pick_import_name_and_id(&profile.name, options.name_override.as_deref(), &lost)?;
                profile.name = next_name;
                profile.id = next_id;
            }
            Ok(())
        })();

        if let Err(err) = created {
            if has_secrets {
                let _ = SecretVault::set(self.vault, &vault_id, &ProfileSecrets::default());
            }
            return Err(err);
        }

        let cleanup_profile = |id: &ProfileId| {
            let _ = self.profiles.delete(id);
            if has_secrets {
                let _ = SecretVault::set(self.vault, &vault_id, &ProfileSecrets::default());
            }
        };
        if let Some(staged) = unpacked.disk
            && let Err(err) = self.bundles.commit_disk(&profile.id, staged).step("install the imported profile's disk")
        {
            cleanup_profile(&profile.id);
            return Err(err);
        }
        if let Some(staged) = unpacked.user_data
            && let Err(err) = self
                .bundles
                .commit_user_data(&profile.id, staged)
                .step("install the imported profile's user data")
        {
            cleanup_profile(&profile.id);
            return Err(err);
        }
        if !imported_permissions.is_empty()
            && let Err(err) = self
                .profiles
                .set_harness_permissions(&profile.id, &imported_permissions)
                .step("save imported harness permissions")
        {
            cleanup_profile(&profile.id);
            return Err(err);
        }

        Ok((profile, unpacked.manifest))
    }

    /// Restores any pending cross-OS user data staged during import into a newly started profile.
    pub fn apply_pending_user_data(
        &self,
        id: &ProfileId,
        guest_data: &dyn GuestUserData,
    ) -> Result<bool, AppError> {
        let profile = load(self.profiles, id)?;
        self.bundles
            .apply_pending_user_data(id, &mut |tar_gz| guest_data.restore_home(&profile, tar_gz))
            .step("restore the imported profile's user data")
    }

    fn collect_export_state(
        &self,
        profile: &Profile,
        include_secrets: bool,
    ) -> Result<(PublicExit, Option<ProfileSecrets>), AppError> {
        let mut secrets = if include_secrets {
            let mut s = match &profile.vault_id {
                Some(key) => SecretVault::get(self.vault, key).step("read the profile's secrets")?,
                None => kept(self.vault, profile)?,
            };
            s.disk_key = None;
            Some(s)
        } else {
            None
        };

        let resolved_exit = if let PublicExit::Saved { id } = &profile.exit {
            let saved = self
                .proxies
                .load(id)
                .step("load saved proxy")?
                .ok_or_else(|| AppError::ProxyNotFound(id.clone()))?;
            if let Some(s) = secrets.as_mut() {
                // Drop any stale inline exit credentials before copying the saved proxy's password.
                s.exit = ExitSecrets::default();
                if include_secrets && saved.proxy.user.is_some() {
                    let ps = crate::stored::saved_secrets(&saved, self.vault, self.proxies)?;
                    s.exit.proxy_password = ps.password;
                }
            }
            saved.public_exit()
        } else {
            profile.exit.clone()
        };

        Ok((resolved_exit, secrets))
    }

    fn pick_import_name_and_id(
        &self,
        bundle_name: &str,
        override_name: Option<&str>,
        lost: &[ProfileId],
    ) -> Result<(String, ProfileId), AppError> {
        let profiles = self.profiles.list().step("list profiles")?;
        let name = if let Some(custom) = override_name {
            let checked = profile_name(custom)?;
            if userdata::name_taken(&checked, &profiles) {
                return Err(AppError::Exists(checked));
            }
            checked
        } else {
            userdata::non_colliding_name(bundle_name, &profiles)
        };
        let unreadable = self.profiles.unreadable().step("read the profile folders")?;
        let taken = |id: &ProfileId| {
            profiles.iter().any(|p| &p.id == id)
                || unreadable.iter().any(|u| u.folder == id.as_str())
                || lost.contains(id)
        };
        let id = ProfileId::from_name(&name, taken, &mut rand::rng());
        Ok((name, id))
    }
}

#[cfg(test)]
#[path = "bundle_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "bundle_encrypted_tests.rs"]
mod encrypted_tests;
