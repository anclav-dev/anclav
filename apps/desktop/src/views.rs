//! The shapes the page reads (mirrors of `web/src/shared/api-types.ts`; a field
//! renamed here must be renamed there) and how the core's values map to them.
//! Secrets never get here: an exit shows its endpoint and user, never a password
//! or a key.

use anclav_app::{MachinePhase, MachineReach, RuntimeStatus};
use anclav_domain::{
    Components, ExitPin, HostBuildMode, InstallProgress, PinMismatch, Profile, ProfileColor, ProfileIcon,
    ProfileId, SavedProxy, ServerMode,
};
use serde::Serialize;

#[path = "check_views.rs"]
mod check_views;
#[path = "exit_views.rs"]
mod exit_views;
#[path = "idle_views.rs"]
mod idle_views;
#[path = "profile_server_view.rs"]
mod server_info;
pub use crate::browser::{BrowserCap, BrowserView};
pub use crate::device_views::{
    CpuModelOption, DeviceChoices, DeviceView, Hardware, ResourcesView, SizesView, cpu_models, device,
    device_choices, hardware,
};
use crate::error::{Code, CommandError};
pub use check_views::{CheckView, FindingView, check, finding};
pub use exit_views::{ExitView, exit, exit_for, exit_kind, exit_kind_for, exit_kind_with};
pub(crate) use idle_views::{AutoStop, auto_stop_from_events};
pub use idle_views::{IdleStatusView, StopReason};
pub use server_info::ServerProfileInfo;

/// Where a profile's machine is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ProfileState {
    Stopped,
    Starting,
    Running,
    Stopping,
    Failed,
}

/// What the app itself is doing to a machine right now: it overrides what the
/// machine reports, which passes through «stopped» between a provisioning boot and
/// the real one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doing {
    Starting,
    Stopping,
}

pub fn state(status: &RuntimeStatus, doing: Option<Doing>) -> ProfileState {
    match (doing, status) {
        (Some(Doing::Starting), _) => ProfileState::Starting,
        (Some(Doing::Stopping), _) => ProfileState::Stopping,
        (None, RuntimeStatus::Running { phase, .. }) => match phase {
            MachinePhase::Ready => ProfileState::Running,
            MachinePhase::Booting | MachinePhase::Applied => ProfileState::Starting,
            MachinePhase::Stopping => ProfileState::Stopping,
            MachinePhase::Failed => ProfileState::Failed,
        },
        (None, RuntimeStatus::Stopped { error: Some(_), .. }) => ProfileState::Failed,
        (None, RuntimeStatus::Stopped { .. }) => ProfileState::Stopped,
    }
}

/// Why the machine is not running as it should, when it says: a code the page
/// words, its English only as the detail to copy.
pub fn failure(status: &RuntimeStatus) -> Option<CommandError> {
    let (RuntimeStatus::Running { error, .. } | RuntimeStatus::Stopped { error, .. }) = status;
    error
        .as_ref()
        .map(|f| crate::error_codes::fault(f, Code::MachineFailed))
}

pub fn profile_id(id: &str) -> Result<ProfileId, CommandError> {
    ProfileId::try_from(id).map_err(|_| CommandError::new(Code::ProfileNotFound))
}

#[expect(clippy::struct_excessive_bools, reason = "serialized profile summary flags")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileSummary {
    pub id: String,
    pub name: String,
    pub state: ProfileState,
    /// Stopped by itself: nothing in it was used for the idle time.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub stopped_idle: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop_reason: Option<StopReason>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop_battery_percent: Option<u8>,
    pub exit: &'static str,
    pub hardware: Hardware,
    /// How many projects the profile syncs.
    pub projects: usize,
    /// Why its running machine's exit does not work, when it does not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_down: Option<String>,
    /// Which hop (`"entry"` or `"exit"`) failed when `exit_down` is set (ADR 0029).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_hop: Option<String>,
    /// Active exit pin mismatch while the network is paused fail-closed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pin_mismatch: Option<PinMismatch>,
    #[serde(flatten)]
    pub browser: BrowserView,
    /// Whether this profile can open pages in its own browser right now.
    pub browser_cap: BrowserCap,
    /// How a harness install in the machine stands while it runs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub install: Option<InstallProgress>,
    /// Booted from an older image; a restart updates it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub image_older: bool,
    /// Server reach (`connected` or `unreachable`); omitted for local or stopped.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reach: Option<&'static str>,
    /// Unreachable server timestamp (Unix seconds); machine keeps running there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unreachable_since: Option<u64>,
    /// Single-level folder id this profile belongs to, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// Custom icon shown in the sidebar, overview, header and switcher.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<ProfileIcon>,
    /// Custom tint colour for the profile's icon.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<ProfileColor>,
    /// Optional lowercase tags for filtering and organizing profiles.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// Where the machine runs (`"local"` or `"server"`).
    pub location: &'static str,
    /// Execution runtime (`"micro_vm"` or `"direct_host"` for non-KVM VPS).
    pub runtime_mode: ServerMode,
    /// Name of the server hosting this profile when `location == "server"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_name: Option<String>,
    /// Configured virtual disk size in MiB.
    pub disk_mib: u32,
    /// Last active timestamp (seconds since the Unix epoch), if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_used: Option<u64>,
    /// Profile's optional device-identity, AI agents, and Vault modules.
    pub persona_enabled: bool,
    pub agents_enabled: bool,
    pub vault_enabled: bool,
    /// Whether its disk is encrypted at rest (local AES-256 or server `gocryptfs`).
    pub encrypted: bool,
    /// Optional components (ADR 0018): `["browser"]` or none.
    pub components: Components,
    /// Keeps the machine from stopping automatically when idle.
    pub keep_awake: bool,
    /// Live smart idle state while running.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub idle: Option<IdleStatusView>,
}

pub fn summary(profile: &Profile, status: &RuntimeStatus, doing: Option<Doing>) -> ProfileSummary {
    let state = state(status, doing);
    let stopped_idle =
        state == ProfileState::Stopped && matches!(status, RuntimeStatus::Stopped { idle: true, .. });
    ProfileSummary {
        id: profile.id.to_string(),
        name: profile.name.clone(),
        state,
        stopped_idle,
        stop_reason: stopped_idle.then_some(StopReason::Idle),
        stop_battery_percent: None,
        exit: exit_kind(&profile.exit),
        hardware: hardware(&profile.device, &profile.resources, profile.persona_enabled),
        projects: profile.projects.len(),
        exit_down: status.exit_down().map(str::to_owned),
        exit_hop: status.exit_hop().map(str::to_owned),
        pin_mismatch: status.pin_mismatch().cloned(),
        browser: BrowserView::of(profile, status),
        browser_cap: BrowserCap::NotInstalled,
        install: match status {
            RuntimeStatus::Running { install, .. } => install.clone(),
            RuntimeStatus::Stopped { .. } => None,
        },
        image_older: false,
        reach: match status {
            RuntimeStatus::Running { reach, .. } => match reach {
                MachineReach::Connected => Some("connected"),
                MachineReach::Unreachable { .. } => Some("unreachable"),
                MachineReach::Local => None,
            },
            RuntimeStatus::Stopped { .. } => None,
        },
        unreachable_since: match status {
            RuntimeStatus::Running {
                reach: MachineReach::Unreachable { since },
                ..
            } => Some(*since),
            _ => None,
        },
        folder: profile.folder.as_ref().map(ToString::to_string),
        icon: profile.icon,
        color: profile.color,
        tags: profile.tags.clone(),
        location: if profile.location.is_local() {
            "local"
        } else {
            "server"
        },
        runtime_mode: profile.runtime_mode,
        server_name: None,
        disk_mib: profile.resources.disk_mib,
        last_used: None,
        persona_enabled: profile.persona_enabled,
        agents_enabled: profile.agents_enabled,
        vault_enabled: profile.vault_enabled,
        encrypted: profile.encrypted,
        components: profile.components.clone(),
        keep_awake: profile.keep_awake,
        idle: idle_views::idle_status(status, doing),
    }
}

/// Summary enriched with resolved exit kind, image freshness, and browser capability.
pub fn summary_with(
    profile: &Profile,
    status: &RuntimeStatus,
    doing: Option<Doing>,
    saved_proxy: Option<&SavedProxy>,
    image_older: bool,
    browser_cap: BrowserCap,
) -> ProfileSummary {
    let mut s = summary(profile, status, doing);
    s.exit = exit_kind_for(&profile.exit, saved_proxy);
    s.image_older = image_older;
    s.browser_cap = browser_cap;
    s
}

#[expect(clippy::struct_excessive_bools, reason = "serialized UI view fields")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileDetail {
    #[serde(flatten)]
    pub summary: ProfileSummary,
    #[serde(flatten)]
    pub server_info: ServerProfileInfo,
    pub device: DeviceView,
    pub resources: ResourcesView,
    pub sizes: SizesView,
    pub exit_view: ExitView,
    /// Optional fail-closed lock on the observed exit IP or country.
    pub exit_pin: ExitPin,
    /// SSH config host alias for agent apps (`anclav-<id>`).
    pub ssh_alias: String,
    /// Whether Anclav manages `~/.ssh/config` host entries.
    pub ssh_config_enabled: bool,
    /// Whether this local profile opts into the host build bridge (ADR 0030).
    pub host_build_enabled: bool,
    /// Host build bridge execution mode (`off`, `restricted`, or `full`, ADR 0030).
    pub host_build_mode: HostBuildMode,
    /// Something changed since the running machine started.
    pub stale: bool,
    /// Its exit changed since boot (traffic still leaves through the booted one).
    pub exit_changed: bool,
    /// Started by an older version of Anclav: a restart brings it up to date.
    pub outdated: bool,
    /// Why the machine failed, when it says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<CommandError>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check: Option<CheckView>,
    pub privacy: crate::privacy::PrivacyView,
    /// Host values just given to the device: told once by the save response.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub names_host: Vec<FindingView>,
    /// Live listening/forwarded ports merged with saved pinned ports (ADR 0023).
    pub ports: Vec<crate::ports::PortView>,
    /// Optional user-written notes for this profile.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// Non-fatal post-commit cleanup warnings (told once by `encrypt_profile`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cleanup_warnings: Vec<String>,
}

#[cfg(test)]
#[path = "views_tests.rs"]
pub(crate) mod tests;
