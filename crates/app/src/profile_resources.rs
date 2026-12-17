//! What the computer gives a profile's machine: its cores, memory and disk.

use anclav_domain::{Profile, ProfileId, ResourceLimits, ResourceWarning, Resources, ServerMode, SizeRange};

use super::{ProfileService, changed};
use crate::error::{AppError, StepExt};
use crate::ports::{HostInfo, ProfileStore, SecretVault};
use crate::stored::{load, update};

impl<S: ProfileStore, H: HostInfo, V: SecretVault> ProfileService<'_, S, H, V> {
    /// The hardware-aware cores, memory and disk a new profile gets on this host.
    pub fn new_resources(&self) -> Resources {
        Resources::recommended(self.host.limits())
    }

    /// Hardware-aware defaults for a new profile on a remote server whose probed
    /// free space (`server_free_bytes`) may be smaller than this host's.
    pub fn new_resources_for_server(&self, server_free_bytes: Option<u64>) -> Resources {
        let limits = match server_free_bytes {
            Some(free) => self.host.limits().capping_free_disk_bytes(free),
            None => self.host.limits(),
        };
        Resources::recommended(limits)
    }

    /// The host's current resource limits (for clamping creation presets).
    pub fn host_limits(&self) -> ResourceLimits {
        self.host.limits()
    }

    /// The sizes the profile's machine may take now: the host's, and no smaller
    /// disk once its disk exists (a disk only grows).
    pub fn sizes(&self, profile: &Profile) -> Result<SizeRange, AppError> {
        let mut sizes = self
            .host
            .limits()
            .keeping_disk(profile.resources.disk_mib)
            .sizes();
        if self.disk_made(&profile.id)? {
            sizes.min_disk_mib = sizes.min_disk_mib.max(profile.resources.disk_mib);
        }
        Ok(sizes)
    }

    /// What these sizes cost this host (valid ones are never refused for it).
    pub fn resource_warnings(&self, resources: &Resources) -> Vec<ResourceWarning> {
        resources.warnings(self.host.limits())
    }

    fn disk_made(&self, id: &ProfileId) -> Result<bool, AppError> {
        Ok(self.store.state(id).step("load machine state")?.image.is_some())
    }

    /// Replaces the machine's cores, memory and disk; a running machine gets them
    /// on its next start. A disk that exists already only grows, and a larger
    /// one is grown by the guest (a new revision for it to apply).
    pub fn update_resources(&self, id: &ProfileId, resources: Resources) -> Result<Profile, AppError> {
        // A disk that exists stays valid at its size even if the volume shrank.
        let have = load(self.store, id)?.resources.disk_mib;
        resources.validate(self.host.limits().keeping_disk(have))?;
        changed(update(self.store, id, |profile| {
            let have = profile.resources.disk_mib;
            // Read under the lock a start makes the disk under: a disk made
            // meanwhile is never shrunk.
            if resources.disk_mib < have && self.disk_made(id)? {
                return Err(AppError::DiskShrink {
                    have,
                    want: resources.disk_mib,
                });
            }
            if resources.disk_mib != have {
                profile.device_revision += 1;
            }
            profile.resources = resources;
            Ok(())
        }))
    }
}

/// Optional module flags and runtime mode chosen when creating a new profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewProfileOptions {
    pub persona_enabled: bool,
    pub agents_enabled: bool,
    pub vault_enabled: bool,
    pub runtime_mode: ServerMode,
}

impl Default for NewProfileOptions {
    fn default() -> Self {
        Self {
            persona_enabled: false,
            agents_enabled: true,
            vault_enabled: false,
            runtime_mode: ServerMode::MicroVm,
        }
    }
}

#[allow(clippy::too_many_arguments, reason = "constructs an initial Profile record")]
pub(super) fn new_profile(
    id: ProfileId,
    name: String,
    device: anclav_domain::Device,
    resources: Resources,
    vault_id: anclav_domain::VaultId,
    location: anclav_domain::Location,
    encrypted: bool,
    folder: Option<anclav_domain::FolderId>,
    options: NewProfileOptions,
) -> Profile {
    let direct = options.runtime_mode.is_direct_host() && !location.is_local();
    let runtime_mode = if direct {
        ServerMode::DirectHost
    } else {
        ServerMode::MicroVm
    };
    Profile {
        id,
        name,
        device,
        resources,
        device_revision: 1,
        exit: if direct {
            anclav_domain::PublicExit::System
        } else {
            anclav_domain::PublicExit::None
        },
        entry: anclav_domain::EntryOverride::Inherit,
        exit_pin: anclav_domain::ExitPin::Off,
        projects: vec![],
        presets: anclav_domain::Presets::default(),
        browser: Some(anclav_domain::BrowserPersona::generate(&mut rand::rng())),
        components: anclav_domain::Components::default(),
        vault_id: Some(vault_id),
        harnesses: std::collections::BTreeMap::new(),
        providers: std::collections::BTreeSet::new(),
        signs_in: std::collections::BTreeSet::new(),
        accounts: std::collections::BTreeMap::new(),
        forget_other_accounts: false,
        endpoints: Vec::new(),
        claude_code_endpoint: None,
        endpoint_keys: std::collections::BTreeSet::new(),
        variables: std::collections::BTreeSet::new(),
        location,
        runtime_mode,
        encrypted: !direct && encrypted,
        journal: anclav_domain::JournalSettings::default(),
        folder,
        icon: None,
        color: None,
        host_build_mode: anclav_domain::HostBuildMode::Off,
        persona_enabled: !direct && options.persona_enabled,
        agents_enabled: options.agents_enabled,
        vault_enabled: options.vault_enabled,
        pinned_ports: Vec::new(),
        ephemeral: false,
        ephemeral_expires_at: None,
        notes: None,
        tags: Vec::new(),
        keep_awake: false,
    }
}
