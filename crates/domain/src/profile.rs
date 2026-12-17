//! A profile: one private machine, named by the person, with its isolated device identity.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::browser::BrowserPersona;
use crate::component::Components;
use crate::device::Device;
use crate::endpoint::{Endpoint, EndpointName};
use crate::entry::EntryOverride;
use crate::exit_pin::ExitPin;
use crate::folder::FolderId;
use crate::harness::{AccountSet, BootAccounts, Harness, SettledSet};
use crate::host_build_mode::HostBuildMode;
use crate::ids::VaultId;
use crate::journal::JournalSettings;
use crate::privacy::Presets;
use crate::profile_style::{ProfileColor, ProfileIcon};
use crate::project::Project;
use crate::provider::Provider;
use crate::resources::Resources;
use crate::secrets::PublicExit;
use crate::server::{Location, ServerMode};
use crate::variables::SecretName;

#[derive(Debug, Error, PartialEq, Eq)]
#[error("profile id must be 1–40 lowercase letters, digits or '-'")]
pub struct ProfileIdError;

/// Stable key of a profile: names its folder and its machine.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ProfileId(String);

const PROFILE_ID_MAX: usize = 40;

impl ProfileId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ProfileId {
    type Error = ProfileIdError;
    fn try_from(s: String) -> Result<Self, ProfileIdError> {
        let ok = (1..=PROFILE_ID_MAX).contains(&s.len())
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            && !s.starts_with('-');
        if ok { Ok(Self(s)) } else { Err(ProfileIdError) }
    }
}

impl TryFrom<&str> for ProfileId {
    type Error = ProfileIdError;
    fn try_from(s: &str) -> Result<Self, ProfileIdError> {
        Self::try_from(s.to_owned())
    }
}

impl From<ProfileId> for String {
    fn from(v: ProfileId) -> Self {
        v.0
    }
}

impl std::fmt::Display for ProfileId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[path = "profile_stored.rs"]
mod stored;

#[expect(
    clippy::struct_excessive_bools,
    reason = "independent profile module and encryption flags"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "stored::StoredProfile")]
pub struct Profile {
    pub id: ProfileId,
    pub name: String,
    /// What the machine says about itself: made up, the same on every start.
    pub device: Device,
    /// What the host really gives the machine: its cores, memory and disk.
    pub resources: Resources,
    /// Bumped on every change the guest applies itself (the device, a larger
    /// disk); the guest applies a revision it has not seen.
    pub device_revision: u32,
    /// Where the machine's traffic leaves; takes effect on the next start. Its secrets
    /// are kept apart (`anclav_app::SecretVault`), so a profile can be stored as is.
    #[serde(default = "PublicExit::stored_before_exits")]
    pub exit: PublicExit,
    /// Optional fail-closed first hop before `exit` (ADR 0029); inherits app default.
    #[serde(default, skip_serializing_if = "EntryOverride::is_inherit")]
    pub entry: EntryOverride,
    /// Optional fail-closed lock on the observed exit IP or country.
    #[serde(default, skip_serializing_if = "ExitPin::is_off")]
    pub exit_pin: ExitPin,
    /// Host folders kept in sync with the machine's `~/work` while it runs.
    #[serde(default)]
    pub projects: Vec<Project>,
    /// Telemetry turned off per harness, and hosts refused; all presets are on for a
    /// profile stored before they existed, as for a new one.
    #[serde(default)]
    pub presets: Presets,
    /// The device its browser shows; drawn when the browser first starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub browser: Option<BrowserPersona>,
    /// The optional components it has on (ADR 0018); always written, so an
    /// empty set stays empty. A profile stored before they existed has the
    /// browser.
    #[serde(default = "Components::stored_before_components")]
    pub components: Components,
    /// Where the exit's secrets are in the vault; profiles made before it existed
    /// get one when their secrets are moved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vault_id: Option<VaultId>,
    /// Harnesses installed in the machine, with their versions (ADR 0011).
    /// One the catalog no longer has is skipped when it is read.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub harnesses: BTreeMap<Harness, String>,
    /// Harnesses the person signs in to instead of giving them keys (ADR 0011).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub signs_in: BTreeSet<Harness>,
    /// Several accounts of a harness (ADR 0037): the person's names for them
    /// and the one in use. The tokens stay in the machine.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub accounts: BTreeMap<Harness, AccountSet>,
    /// A copy that took none of the other accounts: until its machine says
    /// it removed their folders, each start does it again (ADR 0037).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub forget_other_accounts: bool,
    /// Providers whose keys the vault keeps for it; the keys are only there.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub providers: BTreeSet<Provider>,
    /// The person's own model endpoints (ADR 0016).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub endpoints: Vec<Endpoint>,
    /// Endpoints whose keys the vault keeps; the keys are only there.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub endpoint_keys: BTreeSet<EndpointName>,
    /// The endpoint Claude Code uses in place of Anthropic (ADR 0016).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claude_code_endpoint: Option<EndpointName>,
    /// The person's own secret variables the vault keeps for it (ADR 0016); the
    /// values are only there.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub variables: BTreeSet<SecretName>,
    /// Where the machine lives (ADR 0019): here for every profile made before
    /// servers existed.
    #[serde(default, skip_serializing_if = "Location::is_local")]
    pub location: Location,
    /// Execution mode on a remote server (`MicroVm` vs non-KVM `DirectHost`, ADR 0032).
    #[serde(default, skip_serializing_if = "ServerMode::is_micro_vm")]
    pub runtime_mode: ServerMode,
    /// Whether this server profile's folder is backed by a `gocryptfs` container (ADR 0019).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub encrypted: bool,
    /// The agents' request journal (ADR 0025).
    #[serde(default, skip_serializing_if = "JournalSettings::is_default")]
    pub journal: JournalSettings,
    /// Single-level folder this profile belongs to, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<FolderId>,
    /// Custom icon shown in the sidebar, overview, header and switcher.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<ProfileIcon>,
    /// Custom tint colour for the profile's icon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<ProfileColor>,
    /// Host build bridge mode for this local profile (`vsock:7003`, ADR 0030).
    /// Accepts legacy `"host_build_enabled": true/false` on disk (`host_build_mode`
    /// takes precedence when both keys are present).
    #[serde(default, skip_serializing_if = "HostBuildMode::is_off")]
    pub host_build_mode: HostBuildMode,
    /// Whether the optional isolated device-identity module is enabled.
    /// Existing profiles stored before this field existed keep it enabled (`true`);
    /// newly created profiles start with it off (`false`) unless opted in.
    #[serde(default = "default_true")]
    pub persona_enabled: bool,
    /// Whether the AI agents module is enabled (controls `Providers`, `Journal`,
    /// `Connect`, and `Host Build Bridge` surfaces without deleting saved keys
    /// or installed tools). Existing profiles default to `true`.
    #[serde(default = "default_true")]
    pub agents_enabled: bool,
    /// Whether the optional per-profile encrypted credentials Vault module is enabled.
    /// Existing profiles default to `false`; toggling takes effect immediately without
    /// restarting the VM and never removes stored vault entries.
    #[serde(default)]
    pub vault_enabled: bool,
    /// Guest TCP ports pinned to auto-forward to `127.0.0.1` whenever they listen (ADR 0023).
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::port_forward::deserialize_pinned_ports"
    )]
    pub pinned_ports: Vec<u16>,
    /// Disposable VM profile (`anclav run`), auto-deleted when its session ends or TTL expires.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ephemeral: bool,
    /// Unix timestamp (seconds) after which an abandoned ephemeral profile is automatically pruned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ephemeral_expires_at: Option<u64>,
    /// Optional user-written notes about this profile (max 2 000 chars, never sent to guest).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// Optional lowercase tags for filtering and organizing profiles (max 12 tags, never sent to guest).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// Keeps this machine awake regardless of the global idle auto-stop timer.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_awake: bool,
}

pub(super) const fn default_true() -> bool {
    true
}

impl Profile {
    /// The endpoint `harness` is pointed at as a whole: Claude Code's choice.
    pub fn via(&self, harness: Harness) -> Option<&Endpoint> {
        let name = self
            .claude_code_endpoint
            .as_ref()
            .filter(|_| harness == Harness::ClaudeCode)?;
        self.endpoints.iter().find(|e| &e.name == name)
    }

    /// Its accounts as the machine keeps them, numbers only (ADR 0037): the
    /// harnesses it has several of.
    pub fn settled_accounts(&self) -> Vec<SettledSet> {
        self.accounts.iter().map(|(h, set)| set.settled(*h)).collect()
    }

    /// What its run boots make of the machine's accounts: its sets, and the
    /// tool's own place for every other harness that can have accounts apart
    /// (a pointer the profile does not know of goes; no folder does). For a
    /// copy that took none of the other accounts, their folders go too.
    pub fn boot_accounts(&self) -> BootAccounts {
        let mut sets = self.settled_accounts();
        sets.extend(self.forgotten_accounts());
        BootAccounts {
            sets,
            forget: self.forget_other_accounts,
        }
    }

    /// What a copy that took none of the other accounts forgets of them:
    /// every harness that can have accounts apart and has no set here.
    pub fn forgotten_accounts(&self) -> Vec<SettledSet> {
        Harness::ALL
            .into_iter()
            .filter(|h| h.accounts_apart() && !self.accounts.contains_key(h))
            .map(SettledSet::none)
            .collect()
    }

    /// Whether its machine gets the browser.
    pub fn has_browser(&self) -> bool {
        self.components.has(crate::Component::Browser)
    }

    /// Whether this profile runs directly on a non-KVM Linux VPS (ADR 0032).
    pub const fn is_direct_host(&self) -> bool {
        self.runtime_mode.is_direct_host()
    }

    /// Whether this disposable profile has expired at Unix timestamp `now_secs`.
    pub fn is_expired_ephemeral(&self, now_secs: u64) -> bool {
        self.ephemeral && self.ephemeral_expires_at.is_some_and(|exp| now_secs >= exp)
    }
}

#[cfg(test)]
#[path = "profile_tests.rs"]
mod tests;
