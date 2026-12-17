//! Making, changing and removing profiles.

use anclav_domain::{
    Device, FolderId, HostBuildMode, Location, PresetChange, Profile, ProfileColor, ProfileIcon, ProfileId,
    ProfileSecrets, Resources, VaultId, profile_name,
};
#[cfg(test)]
use anclav_domain::{Exit, ExitPin, ProxyId, PublicExit};
use rand::Rng;

use crate::check::{Finding, device_names_host};
use crate::error::{AppError, StepExt};
use crate::ports::{HostFacts, HostInfo, MachineDisks, MachineRuntime, ProfileStore, SecretVault, SshKeys};
#[cfg(test)]
use crate::ports::{ProxyStore, RuntimeStatus};
use crate::stored::{load, update};

#[derive(Debug)]
pub struct ProfileService<'a, S, H, V> {
    pub(crate) store: &'a S,
    pub(crate) host: &'a H,
    pub(crate) vault: &'a V,
}

impl<'a, S: ProfileStore, H: HostInfo, V: SecretVault> ProfileService<'a, S, H, V> {
    pub fn new(store: &'a S, host: &'a H, vault: &'a V) -> Self {
        Self { store, host, vault }
    }

    /// A device as a new profile would get it; nothing is saved.
    pub fn draw(&self, rng: &mut impl Rng) -> Device {
        Device::generate(rng, &self.host.login_name())
    }

    pub fn list(&self) -> Result<Vec<Profile>, AppError> {
        self.store.list().step("list profiles")
    }

    /// Profile folders whose profile cannot be read; shown, never touched.
    pub fn unreadable(&self) -> Result<Vec<crate::ports::UnreadableProfile>, AppError> {
        self.store.unreadable().step("read the profile folders")
    }

    pub fn get(&self, id: &ProfileId) -> Result<Profile, AppError> {
        load(self.store, id)
    }

    /// A new profile with a freshly drawn device.
    pub fn create(&self, name: &str, rng: &mut impl Rng) -> Result<Profile, AppError> {
        self.create_with(name, self.draw(rng), self.new_resources(), Location::Local)
    }

    /// A new profile with a device drawn before (shown to the person first) and no
    /// exit yet (`set_exit` gives it one), living at `location` (a server's from
    /// `ServersService::place`).
    pub fn create_with(
        &self,
        name: &str,
        device: Device,
        resources: Resources,
        location: Location,
    ) -> Result<Profile, AppError> {
        self.create_in_folder(name, device, resources, location, None)
    }

    /// As [`Self::create_with`], writing `folder` into the profile atomically on
    /// creation. Callers that pass `Some` should verify the folder exists under
    /// `FolderService::with_verified_folder`.
    pub fn create_in_folder(
        &self,
        name: &str,
        device: Device,
        resources: Resources,
        location: Location,
        folder: Option<FolderId>,
    ) -> Result<Profile, AppError> {
        self.create_inner(
            name,
            device,
            resources,
            location,
            folder,
            false,
            NewProfileOptions::default(),
        )
    }

    /// As [`Self::create_in_folder`], opting in or out of the isolated device-identity module.
    pub fn create_in_folder_with_persona(
        &self,
        name: &str,
        device: Device,
        resources: Resources,
        location: Location,
        folder: Option<FolderId>,
        persona_enabled: bool,
    ) -> Result<Profile, AppError> {
        self.create_in_folder_with_options(
            name,
            device,
            resources,
            location,
            folder,
            NewProfileOptions {
                persona_enabled,
                ..NewProfileOptions::default()
            },
        )
    }

    /// As [`Self::create_in_folder`], setting the profile's optional module toggles on creation.
    pub fn create_in_folder_with_options(
        &self,
        name: &str,
        device: Device,
        resources: Resources,
        location: Location,
        folder: Option<FolderId>,
        options: NewProfileOptions,
    ) -> Result<Profile, AppError> {
        self.create_inner(name, device, resources, location, folder, false, options)
    }

    #[expect(clippy::too_many_arguments, reason = "internal profile creation helper")]
    pub(crate) fn create_inner(
        &self,
        name: &str,
        device: Device,
        resources: Resources,
        location: Location,
        folder: Option<FolderId>,
        encrypted: bool,
        options: NewProfileOptions,
    ) -> Result<Profile, AppError> {
        let (profile, _) =
            self.create_inner_with_key(name, device, resources, location, folder, encrypted, options)?;
        Ok(profile)
    }

    /// `name` as no profile has it yet, and an id from it no profile holds (nor
    /// one of `lost`).
    pub(crate) fn free_name_and_id(
        &self,
        name: &str,
        lost: &[ProfileId],
    ) -> Result<(String, ProfileId), AppError> {
        let profiles = self.list()?;
        let name = free_name(name, &profiles, None)?;
        // A folder that cannot be read still holds its id.
        let unreadable = self.unreadable()?;
        let taken = |id: &ProfileId| {
            profiles.iter().any(|p| &p.id == id)
                || unreadable.iter().any(|u| u.folder == id.as_str())
                || lost.contains(id)
        };
        let id = ProfileId::from_name(&name, taken, &mut rand::rng());
        Ok((name, id))
    }

    /// Gives the profile another name, checked as a new profile's is; its id, and
    /// so its machine and its ssh entry, stay.
    pub fn rename(&self, id: &ProfileId, name: &str) -> Result<Profile, AppError> {
        let profiles = self.list()?;
        let name = free_name(name, &profiles, Some(id))?;
        changed(update(self.store, id, |profile| {
            profile.name = name;
            Ok(())
        }))
    }

    /// Replaces the device; the guest applies it on the next start. A new host
    /// name or user that is one of this host's (`host`: the person's login name
    /// typed as the user) comes back with it, to be told before any check runs
    /// in the machine.
    pub fn update_device(
        &self,
        id: &ProfileId,
        device: Device,
        host: &impl HostFacts,
    ) -> Result<SavedDevice, AppError> {
        device.validate()?;
        let (profile, names_new) = update(self.store, id, |profile| {
            device.validate_user(profile.is_direct_host())?;
            let was = &profile.device;
            if profile.is_direct_host() && was.user != device.user {
                return Err(AppError::DirectHostUnsupported {
                    feature: "changing login user",
                });
            }
            let names_new = was.hostname != device.hostname || was.user != device.user;
            if profile.device != device {
                profile.device = device;
                profile.device_revision += 1;
            }
            Ok(names_new)
        })?;
        let names_host = if names_new {
            device_names_host(&profile.device, host)
        } else {
            Vec::new()
        };
        Ok(SavedDevice { profile, names_host })
    }

    /// Sets the opt-in host build bridge mode for a local profile (ADR 0030).
    pub fn set_host_build_mode(&self, id: &ProfileId, mode: HostBuildMode) -> Result<Profile, AppError> {
        changed(update(self.store, id, |profile| {
            if !profile.location.is_local() {
                return Err(AppError::OnServer(id.clone()));
            }
            profile.host_build_mode = mode;
            Ok(())
        }))
    }

    /// Enables (`Restricted`) or disables (`Off`) the opt-in host build bridge for a local profile (ADR 0030).
    pub fn set_host_build_enabled(&self, id: &ProfileId, enabled: bool) -> Result<Profile, AppError> {
        self.set_host_build_mode(
            id,
            if enabled {
                HostBuildMode::Restricted
            } else {
                HostBuildMode::Off
            },
        )
    }

    /// Enables or disables the optional isolated device-identity module; a running
    /// machine applies the change at its next start.
    pub fn set_persona_enabled(&self, id: &ProfileId, enabled: bool) -> Result<Profile, AppError> {
        changed(update(self.store, id, |profile| {
            if enabled && profile.is_direct_host() {
                return Err(AppError::DirectHostUnsupported {
                    feature: "Device Identity",
                });
            }
            profile.persona_enabled = enabled;
            Ok(())
        }))
    }

    /// Enables or disables the AI agents module (`Providers`, `Journal`,
    /// `Connect`, `Host Build Bridge`) without deleting saved keys or tools.
    pub fn set_agents_enabled(&self, id: &ProfileId, enabled: bool) -> Result<Profile, AppError> {
        changed(update(self.store, id, |profile| {
            profile.agents_enabled = enabled;
            Ok(())
        }))
    }

    /// Enables or disables the optional per-profile encrypted Vault module.
    /// Takes effect immediately without restarting the VM and keeps stored entries.
    pub fn set_vault_enabled(&self, id: &ProfileId, enabled: bool) -> Result<Profile, AppError> {
        changed(update(self.store, id, |profile| {
            profile.vault_enabled = enabled;
            Ok(())
        }))
    }

    /// Sets or resets the profile's custom icon and tint colour.
    /// `ProfileIcon::Box` and `ProfileColor::Default` normalize to `None`.
    pub fn set_appearance(
        &self,
        id: &ProfileId,
        icon: Option<ProfileIcon>,
        color: Option<ProfileColor>,
    ) -> Result<Profile, AppError> {
        changed(update(self.store, id, |profile| {
            profile.icon = ProfileIcon::normalize(icon);
            profile.color = ProfileColor::normalize(color);
            Ok(())
        }))
    }

    /// Changes the no-telemetry presets and the block list, all or none; a running
    /// machine keeps the ones it started with until it restarts.
    pub fn change_presets(&self, id: &ProfileId, changes: &[PresetChange]) -> Result<Profile, AppError> {
        changed(update(self.store, id, |profile| {
            let mut presets = profile.presets.clone();
            for change in changes {
                presets.apply(change.clone())?;
            }
            profile.presets = presets;
            Ok(())
        }))
    }

    /// Secrets the vault keeps for no profile of this data directory (left by an
    /// interrupted delete or an older version); removed when `remove`. With a
    /// profile folder that cannot be read, nothing is removed: its secrets would
    /// look like no profile's.
    pub fn orphan_secrets(&self, remove: bool) -> Result<Vec<VaultId>, AppError> {
        let unreadable = self.store.unreadable().step("read the profile folders")?;
        if !unreadable.is_empty() {
            return Err(AppError::Unreadable(unreadable));
        }
        let used: Vec<VaultId> = self.list()?.into_iter().filter_map(|p| p.vault_id).collect();
        let default_entry_key = VaultId::default_entry();
        let ip_reputation_key = VaultId::ip_reputation();
        let orphans: Vec<VaultId> = self
            .vault
            .keys()
            .step("list the kept secrets")?
            .into_iter()
            .filter(|k| !used.contains(k) && *k != default_entry_key && *k != ip_reputation_key)
            .collect();
        if remove {
            for key in &orphans {
                self.vault
                    .set(key, &ProfileSecrets::default())
                    .step("forget secrets of no profile")?;
            }
        }
        Ok(orphans)
    }

    /// Removes the profile with its disk and keys. The machine must be stopped.
    /// `force` deletes even when a project's last sync did not finish (its newest
    /// changes inside the machine would be lost with the disk).
    pub fn delete(
        &self,
        id: &ProfileId,
        runtime: &impl MachineRuntime,
        disks: &impl MachineDisks,
        keys: &impl SshKeys,
        force: bool,
    ) -> Result<(), AppError> {
        self.delete_with_crypt(id, runtime, disks, keys, &crate::ports::NoopLocalCrypt, force)
    }
}

/// A device as saved.
#[derive(Debug, Clone)]
pub struct SavedDevice {
    pub profile: Profile,
    /// This host's values the new host name or user names ([`device_names_host`]).
    pub names_host: Vec<Finding>,
}

/// A profile's name, checked, and not another profile's (`own`: the profile being
/// renamed, whose name may stay as it is).
fn free_name(name: &str, profiles: &[Profile], own: Option<&ProfileId>) -> Result<String, AppError> {
    let name = profile_name(name)?;
    let taken = profiles
        .iter()
        .filter(|p| Some(&p.id) != own)
        .any(|p| p.name.to_lowercase() == name.to_lowercase());
    if taken {
        return Err(AppError::Exists(name));
    }
    Ok(name)
}

/// The profile as a change left it.
pub(crate) fn changed(updated: Result<(Profile, ()), AppError>) -> Result<Profile, AppError> {
    updated.map(|(profile, ())| profile)
}

#[path = "profiles_crypt.rs"]
mod crypt;
#[cfg(test)]
#[path = "profile_exit_pin_tests.rs"]
mod exit_pin_tests;
#[cfg(test)]
#[path = "persona_tests.rs"]
mod persona_tests;
#[cfg(test)]
#[path = "profiles_tests.rs"]
mod tests;
pub(crate) use crypt::local_disk_key;
#[cfg(test)]
use crypt::sparse_ceiling_gib;
#[path = "profiles_encrypt.rs"]
mod encrypt;
pub use encrypt::EncryptProfileOutcome;
pub(crate) use encrypt::drop_interrupted_container;
#[path = "profiles_clone.rs"]
mod clone;
#[cfg(test)]
#[path = "profiles_clone_tests.rs"]
mod clone_tests;
#[cfg(test)]
#[path = "profiles_encrypt_tests.rs"]
mod encrypt_tests;
#[path = "profiles_exit.rs"]
mod exit;
pub use exit::{ExitAsker, agent_may_set_exit};
#[cfg(test)]
#[path = "local_crypt_tests.rs"]
mod local_crypt_tests;
#[path = "profile_projects.rs"]
mod projects;
pub use projects::ProjectOptions;
#[path = "profile_ports.rs"]
mod ports;
#[path = "profile_resources.rs"]
mod resources;
pub use resources::NewProfileOptions;
