//! On-disk deserialization of [`Profile`] with dual-field backward compatibility
//! for `host_build_mode` and legacy `host_build_enabled`.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use crate::browser::BrowserPersona;
use crate::component::Components;
use crate::device::Device;
use crate::endpoint::{Endpoint, EndpointName};
use crate::entry::EntryOverride;
use crate::exit_pin::ExitPin;
use crate::folder::FolderId;
use crate::harness::{AccountSet, Harness, known_account_sets, known_ids, known_installs};
use crate::host_build_mode::HostBuildMode;
use crate::ids::VaultId;
use crate::journal::JournalSettings;
use crate::privacy::Presets;
use crate::profile::{Profile, ProfileId, default_true};
use crate::profile_style::{ProfileColor, ProfileIcon};
use crate::project::Project;
use crate::provider::Provider;
use crate::resources::Resources;
use crate::secrets::PublicExit;
use crate::server::{Location, ServerMode};
use crate::variables::SecretName;

#[expect(
    clippy::struct_excessive_bools,
    reason = "independent profile module and encryption flags"
)]
#[derive(Deserialize)]
pub(super) struct StoredProfile {
    id: ProfileId,
    name: String,
    device: Device,
    resources: Resources,
    device_revision: u32,
    #[serde(default = "PublicExit::stored_before_exits")]
    exit: PublicExit,
    #[serde(default)]
    entry: EntryOverride,
    #[serde(default)]
    exit_pin: ExitPin,
    #[serde(default)]
    projects: Vec<Project>,
    #[serde(default)]
    presets: Presets,
    #[serde(default)]
    browser: Option<BrowserPersona>,
    #[serde(default = "Components::stored_before_components")]
    components: Components,
    #[serde(default)]
    vault_id: Option<VaultId>,
    #[serde(default, deserialize_with = "known_installs")]
    harnesses: BTreeMap<Harness, String>,
    #[serde(default, deserialize_with = "known_ids")]
    signs_in: BTreeSet<Harness>,
    #[serde(default, deserialize_with = "known_account_sets")]
    accounts: BTreeMap<Harness, AccountSet>,
    #[serde(default)]
    forget_other_accounts: bool,
    #[serde(default)]
    providers: BTreeSet<Provider>,
    #[serde(default)]
    endpoints: Vec<Endpoint>,
    #[serde(default)]
    endpoint_keys: BTreeSet<EndpointName>,
    #[serde(default)]
    claude_code_endpoint: Option<EndpointName>,
    #[serde(default)]
    variables: BTreeSet<SecretName>,
    #[serde(default)]
    location: Location,
    #[serde(default)]
    runtime_mode: ServerMode,
    #[serde(default)]
    encrypted: bool,
    #[serde(default)]
    journal: JournalSettings,
    #[serde(default)]
    folder: Option<FolderId>,
    #[serde(default)]
    icon: Option<ProfileIcon>,
    #[serde(default)]
    color: Option<ProfileColor>,
    #[serde(default)]
    host_build_mode: Option<HostBuildMode>,
    #[serde(default)]
    host_build_enabled: Option<bool>,
    #[serde(default = "default_true")]
    persona_enabled: bool,
    #[serde(default = "default_true")]
    agents_enabled: bool,
    #[serde(default)]
    vault_enabled: bool,
    #[serde(default, deserialize_with = "crate::port_forward::deserialize_pinned_ports")]
    pinned_ports: Vec<u16>,
    #[serde(default)]
    ephemeral: bool,
    #[serde(default)]
    ephemeral_expires_at: Option<u64>,
    #[serde(default, deserialize_with = "crate::profile_meta::deserialize_notes")]
    notes: Option<String>,
    #[serde(default, deserialize_with = "crate::profile_meta::deserialize_tags")]
    tags: Vec<String>,
    #[serde(default)]
    keep_awake: bool,
}

impl From<StoredProfile> for Profile {
    fn from(s: StoredProfile) -> Self {
        let host_build_mode = s.host_build_mode.unwrap_or_else(|| {
            if s.host_build_enabled.unwrap_or(false) {
                HostBuildMode::Restricted
            } else {
                HostBuildMode::Off
            }
        });
        Self {
            id: s.id,
            name: s.name,
            device: s.device,
            resources: s.resources,
            device_revision: s.device_revision,
            exit: s.exit,
            entry: s.entry,
            exit_pin: s.exit_pin,
            projects: s.projects,
            presets: s.presets,
            browser: s.browser,
            components: s.components,
            vault_id: s.vault_id,
            harnesses: s.harnesses,
            signs_in: s.signs_in,
            accounts: s.accounts,
            forget_other_accounts: s.forget_other_accounts,
            providers: s.providers,
            endpoints: s.endpoints,
            endpoint_keys: s.endpoint_keys,
            claude_code_endpoint: s.claude_code_endpoint,
            variables: s.variables,
            location: s.location,
            runtime_mode: s.runtime_mode,
            encrypted: s.encrypted,
            journal: s.journal,
            folder: s.folder,
            icon: ProfileIcon::normalize(s.icon),
            color: ProfileColor::normalize(s.color),
            host_build_mode,
            persona_enabled: s.persona_enabled,
            agents_enabled: s.agents_enabled,
            vault_enabled: s.vault_enabled,
            pinned_ports: s.pinned_ports,
            ephemeral: s.ephemeral,
            ephemeral_expires_at: s.ephemeral_expires_at,
            notes: s.notes,
            tags: s.tags,
            keep_awake: s.keep_awake,
        }
    }
}
