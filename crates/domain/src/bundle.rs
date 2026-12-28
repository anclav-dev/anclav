//! Portable encrypted profile bundle (`.anclav`) domain types and validation.
//! Encryption and streaming container framing live in `anclav-store-fs`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::browser::BrowserPersona;
use crate::component::{Component, Components};
use crate::device::Device;
use crate::endpoint::{Endpoint, EndpointName};
use crate::entry::EntryOverride;
use crate::exit_pin::ExitPin;
use crate::harness::{AccountSet, Harness, HarnessPermissions};
use crate::harness::{known_account_sets, known_ids, known_installs};
use crate::ids::VaultId;
use crate::journal::JournalSettings;
use crate::privacy::Presets;
use crate::profile::{Profile, ProfileId};
use crate::provider::Provider;
use crate::resources::{ResourceLimits, Resources};
use crate::secrets::{ProfileSecrets, PublicExit, PublicProxy};
use crate::variables::SecretName;

#[path = "bundle_import.rs"]
mod import;

/// Original bundle format with a contiguous disk stream.
pub const BUNDLE_FORMAT_VERSION: u16 = 1;
pub const BUNDLE_SPARSE_VERSION: u16 = 2;
/// Minimum user passphrase length in Unicode scalar values.
pub const BUNDLE_MIN_PASSPHRASE_LEN: usize = 8;
/// Maximum user passphrase length in bytes to bound KDF input work.
pub const BUNDLE_MAX_PASSPHRASE_BYTES: usize = 1024;
/// Bound decompression while allowing the largest recommended machine disk (256 GiB).
pub const BUNDLE_MAX_DISK_BYTES: u64 = 256 * 1024 * 1024 * 1024;

/// Typed failures when exporting, inspecting, or importing a `.anclav` bundle.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum BundleError {
    #[error("passphrase must be at least {min} characters")]
    PassphraseTooShort { min: usize },
    #[error("passphrase must be at most {max} bytes")]
    PassphraseTooLong { max: usize },
    #[error("this file is not an anclav profile bundle")]
    InvalidFormat,
    #[error("this profile bundle was created by a newer version (format {0})")]
    UnsupportedVersion(u16),
    #[error("wrong passphrase or damaged profile bundle")]
    InvalidPassphraseOrCorrupt,
    #[error("profile bundle entry exceeds the allowed size limit")]
    TooLarge,
    #[error("not enough free space to import the machine disk")]
    InsufficientDiskSpace,
    #[error(
        "disk exceeds 64 GiB; inspect the bundle and use --allow-large-disk only if you trust its source"
    )]
    LargeDiskConfirmationRequired,
    #[error("symbolic links are not allowed for profile bundles")]
    SymlinkRefused,
    #[error("machine disk export is only available for local profiles")]
    ServerDiskUnsupported,
    #[error("machine disk export is not supported for encrypted profiles")]
    EncryptedDiskUnsupported,
}

/// Validates a new passphrase chosen when exporting a bundle.
pub fn validate_bundle_passphrase(passphrase: &str) -> Result<(), BundleError> {
    if passphrase.chars().count() < BUNDLE_MIN_PASSPHRASE_LEN {
        return Err(BundleError::PassphraseTooShort {
            min: BUNDLE_MIN_PASSPHRASE_LEN,
        });
    }
    if passphrase.len() > BUNDLE_MAX_PASSPHRASE_BYTES {
        return Err(BundleError::PassphraseTooLong {
            max: BUNDLE_MAX_PASSPHRASE_BYTES,
        });
    }
    Ok(())
}

/// Validates a passphrase supplied to unlock an existing bundle (non-empty and bounded).
pub fn validate_unlock_passphrase(passphrase: &str) -> Result<(), BundleError> {
    if passphrase.is_empty() {
        return Err(BundleError::InvalidPassphraseOrCorrupt);
    }
    if passphrase.len() > BUNDLE_MAX_PASSPHRASE_BYTES {
        return Err(BundleError::PassphraseTooLong {
            max: BUNDLE_MAX_PASSPHRASE_BYTES,
        });
    }
    Ok(())
}

/// Options controlling what is packed into a `.anclav` bundle on export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BundleExportOptions {
    /// Include saved credentials (exit/entry auth, API keys, secret variables, Profile Vault logins & 2FA codes).
    pub include_secrets: bool,
    /// Include the profile's local persistent disk image (`disk.raw`).
    pub include_disk: bool,
    /// Force a v1 disk stream for readers without sparse bundle support.
    pub legacy_format: bool,
}

impl Default for BundleExportOptions {
    fn default() -> Self {
        Self {
            include_secrets: true,
            include_disk: false,
            legacy_format: false,
        }
    }
}

pub use import::BundleImportOptions;

/// Pre-export summary for a profile shown in the export dialog.
#[expect(clippy::struct_excessive_bools, reason = "export flags")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleExportInfo {
    pub is_local: bool,
    pub encrypted: bool,
    pub disk_exists: bool,
    pub disk_allocated_bytes: u64,
    pub disk_logical_bytes: u64,
    pub has_secrets: bool,
}

/// Summary returned after writing a `.anclav` bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleExportReport {
    pub manifest: BundleManifest,
    pub output_bytes: u64,
}

/// Self-describing encrypted metadata stored as Entry 0 (`manifest.json`) for fast preview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BundleManifest {
    pub format_version: u16,
    pub exported_at_unix: u64,
    pub app_version: String,
    pub profile_name: String,
    pub resources: Resources,
    pub exit_kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_endpoint: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modules: Vec<String>,
    pub includes_secrets: bool,
    #[serde(default)]
    pub secret_count: usize,
    pub includes_disk: bool,
    #[serde(default)]
    pub disk_logical_bytes: u64,
    #[serde(default)]
    pub disk_allocated_bytes: u64,
}

/// A bundle's `profile.json`, without host-specific state: `ProfileId`, `VaultId`, host `projects`,
/// server `location`/`encrypted`, local `folder`, and opt-in `host_build_enabled`.
#[expect(clippy::struct_excessive_bools, reason = "independent flags")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortableProfile {
    pub name: String,
    pub device: Device,
    pub resources: Resources,
    pub device_revision: u32,
    #[serde(default = "PublicExit::stored_before_exits")]
    pub exit: PublicExit,
    #[serde(default, skip_serializing_if = "EntryOverride::is_inherit")]
    pub entry: EntryOverride,
    #[serde(default, skip_serializing_if = "ExitPin::is_off")]
    pub exit_pin: ExitPin,
    #[serde(default)]
    pub presets: Presets,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub browser: Option<BrowserPersona>,
    #[serde(default = "Components::stored_before_components")]
    pub components: Components,
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "known_installs"
    )]
    pub harnesses: BTreeMap<Harness, String>,
    #[serde(
        default,
        skip_serializing_if = "BTreeSet::is_empty",
        deserialize_with = "known_ids"
    )]
    pub signs_in: BTreeSet<Harness>,
    /// Several accounts and a copy's pending removal of the others (ADR 0037): with the disk.
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "known_account_sets"
    )]
    pub accounts: BTreeMap<Harness, AccountSet>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub forget_other_accounts: bool,
    #[serde(default, skip_serializing_if = "HarnessPermissions::is_empty")]
    pub harness_permissions: HarnessPermissions,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub providers: BTreeSet<Provider>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub endpoints: Vec<Endpoint>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub endpoint_keys: BTreeSet<EndpointName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claude_code_endpoint: Option<EndpointName>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub variables: BTreeSet<SecretName>,
    #[serde(default, skip_serializing_if = "JournalSettings::is_default")]
    pub journal: JournalSettings,
    #[serde(default)]
    pub persona_enabled: bool,
    #[serde(default = "default_agents_enabled")]
    pub agents_enabled: bool,
    #[serde(default)]
    pub vault_enabled: bool,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::port_forward::deserialize_pinned_ports"
    )]
    pub pinned_ports: Vec<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<crate::ProfileIcon>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<crate::ProfileColor>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::profile_meta::deserialize_notes"
    )]
    pub notes: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::profile_meta::deserialize_tags"
    )]
    pub tags: Vec<String>,
}

const fn default_agents_enabled() -> bool {
    true
}

impl PortableProfile {
    /// With `profile`'s accounts (ADR 0037): for a bundle with the disk.
    #[must_use]
    pub fn with_accounts(mut self, profile: &Profile) -> Self {
        self.accounts.clone_from(&profile.accounts);
        self
    }

    /// Builds a portable snapshot from `profile` and its already-resolved `exit`: machine-local
    /// bindings (projects, folders, server, SSH entry) stripped, secrets metadata too unless kept.
    pub fn from_profile(
        profile: &Profile,
        resolved_exit: PublicExit,
        include_secrets: bool,
        include_disk: bool,
    ) -> Self {
        let exit = import::sanitize_exit(resolved_exit, include_secrets);
        let entry = import::sanitize_entry(&profile.entry, include_secrets);
        let exit_pin = if matches!(exit, PublicExit::None) {
            ExitPin::Off
        } else {
            profile.exit_pin.clone()
        };
        let (endpoints, endpoint_keys, claude_code_endpoint) = import::portable_endpoints(
            &profile.endpoints,
            &profile.endpoint_keys,
            profile.claude_code_endpoint.as_ref(),
            include_secrets,
        );
        Self {
            name: profile.name.clone(),
            device: profile.device.clone(),
            resources: profile.resources,
            device_revision: profile.device_revision.max(1),
            exit,
            entry,
            exit_pin,
            presets: profile.presets.clone(),
            browser: profile.browser.clone(),
            components: profile.components.clone(),
            harnesses: if include_disk {
                profile.harnesses.clone()
            } else {
                BTreeMap::new()
            },
            signs_in: profile.signs_in.clone(),
            accounts: BTreeMap::new(),
            forget_other_accounts: include_disk && profile.forget_other_accounts,
            harness_permissions: HarnessPermissions::default(),
            providers: if include_secrets {
                profile.providers.clone()
            } else {
                BTreeSet::new()
            },
            endpoints,
            endpoint_keys,
            claude_code_endpoint,
            variables: if include_secrets {
                profile.variables.clone()
            } else {
                BTreeSet::new()
            },
            journal: profile.journal,
            persona_enabled: profile.persona_enabled,
            agents_enabled: profile.agents_enabled,
            vault_enabled: profile.vault_enabled,
            pinned_ports: profile.pinned_ports.clone(),
            icon: crate::ProfileIcon::normalize(profile.icon),
            color: crate::ProfileColor::normalize(profile.color),
            notes: crate::profile_meta::sanitize_stored_notes(profile.notes.clone()),
            tags: crate::profile_meta::sanitize_stored_tags(profile.tags.clone()),
        }
    }

    /// Attaches per-harness permission modes stored beside `profile.json`.
    #[must_use]
    pub fn with_harness_permissions(mut self, permissions: HarnessPermissions) -> Self {
        self.harness_permissions = permissions;
        self
    }

    /// Validates and materializes a fresh local [`Profile`] with new `id`, `name`, and `vault_id`,
    /// clamping resources to host limits and the unpacked disk; reconciles secret references.
    pub fn into_profile(
        self,
        secrets: Option<ProfileSecrets>,
        id: ProfileId,
        name: String,
        vault_id: Option<VaultId>,
        limits: ResourceLimits,
        actual_disk_bytes: Option<u64>,
    ) -> Result<(Profile, ProfileSecrets), BundleError> {
        import::materialize_profile(self, secrets, id, name, vault_id, limits, actual_disk_bytes)
    }
}

/// Counts portable credential items present in `secrets` (for manifest preview).
pub fn count_portable_secrets(secrets: &ProfileSecrets) -> usize {
    let mut n = 0;
    if !secrets.exit.is_empty() {
        n += 1;
    }
    if !secrets.entry.is_empty() {
        n += 1;
    }
    n += secrets.providers.len();
    n += secrets.endpoints.len();
    n += secrets.variables.len();
    n += secrets.vault.len();
    n
}

/// Describes a resolved `PublicExit` as `(kind, optional public endpoint)` without secrets.
pub fn exit_preview(exit: &PublicExit) -> (String, Option<String>) {
    let proxy_addr = |p: &PublicProxy| {
        if p.host.contains(':') {
            format!("[{}]:{}", p.host, p.port)
        } else {
            format!("{}:{}", p.host, p.port)
        }
    };
    match exit {
        PublicExit::None | PublicExit::Saved { .. } => ("none".to_owned(), None),
        PublicExit::System => ("system".to_owned(), None),
        PublicExit::Http(p) => ("http".to_owned(), Some(proxy_addr(p))),
        PublicExit::Socks5(p) => ("socks5".to_owned(), Some(proxy_addr(p))),
        PublicExit::WireGuard(w) => ("wireguard".to_owned(), Some(w.endpoint.to_string())),
        PublicExit::Tor(_) => ("tor".to_owned(), None),
        PublicExit::Ssh(s) => ("ssh".to_owned(), Some(s.endpoint_label())),
    }
}

/// Lists enabled optional modules for the manifest preview.
pub fn module_labels(profile: &PortableProfile) -> Vec<String> {
    let mut out = Vec::new();
    if profile.components.has(Component::Browser) {
        out.push("browser".to_owned());
    }
    if profile.persona_enabled {
        out.push("persona".to_owned());
    }
    if profile.vault_enabled {
        out.push("vault".to_owned());
    }
    out
}

#[cfg(test)]
#[path = "bundle_tests.rs"]
mod tests;
