//! Lazy discovery cache, view models, and boot-plan projection for «Computer tools» (ADR 0038).
//!
//! Probing this computer's developer tools (`anclav_host_build::discover`) and
//! sandbox cage (`detect_cage`) happens strictly on demand (never in the
//! background at app startup). In-memory per-session grants are cleared when a
//! profile's machine stops or is deleted and are never written to disk.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use anclav_app::{AppError, EnabledToolPlan, MachineRuntime, RuntimeStatus};
use anclav_domain::{
    CustomTool, CustomToolKind, Grant, HostBuildMode, Isolation, Permission, PermissionsState, Profile,
    ProfileId, ToolAsk, profile_subject, tool_capability,
};
use anclav_host_build::{
    Cage, FoundTool, Probe, ToolKind, ToolSetId, custom_tool, detect_cage, discover, merged_tool_search_path,
    select_enabled_tools,
};
use anclav_store_fs::{FsPermissions, Layout};
use serde::Serialize;

use crate::core::Core;
use crate::error::CommandResult;

/// One discovered or user-added tool shown in «Computer tools» (mirrors `ComputerTool` in UI).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComputerToolView {
    pub id: String,
    pub name: String,
    pub kind: ToolKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    pub path: String,
    pub enabled: bool,
    pub grant: Grant,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub custom: bool,
}

/// One tool set shown in «Computer tools» (mirrors `ToolSet` in UI).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolSetView {
    pub id: ToolSetId,
    pub tools: Vec<ComputerToolView>,
}

/// Snapshot returned by computer-tool commands (mirrors `ComputerToolsStatus` in UI).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComputerToolsStatusView {
    pub cage: Cage,
    pub sets: Vec<ToolSetView>,
    pub scanned_at: u64,
}

/// Cached lazy probe of this computer's cage and catalogue tools.
#[derive(Debug, Clone)]
pub(crate) struct DiscoveryCache {
    pub(crate) cage: Cage,
    pub(crate) tools: Vec<FoundTool>,
    pub(crate) scanned_at: u64,
}

/// Shared lazy discovery cache plus in-memory per-session grants (never written to disk).
#[derive(Debug, Default)]
pub struct ToolsCache {
    discovery: Mutex<Option<DiscoveryCache>>,
    session_grants: Mutex<HashMap<String, BTreeSet<String>>>,
    alerted_asks: Mutex<BTreeSet<String>>,
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl ToolsCache {
    /// Returns the cached discovery snapshot, probing this computer on first access only.
    pub(crate) fn get_or_discover(&self) -> DiscoveryCache {
        if let Some(cached) = locked(&self.discovery).clone() {
            return cached;
        }
        self.rescan()
    }

    /// Runs a fresh cheap probe of this computer and replaces the cached snapshot.
    pub(crate) fn rescan(&self) -> DiscoveryCache {
        let fresh = probe_this_computer();
        *locked(&self.discovery) = Some(fresh.clone());
        fresh
    }

    pub(crate) fn set_session_grant(&self, profile_id: &str, tool_id: &str) {
        locked(&self.session_grants)
            .entry(profile_id.to_owned())
            .or_default()
            .insert(tool_id.to_owned());
    }

    pub(crate) fn clear_session_grant(&self, profile_id: &str, tool_id: &str) {
        let mut map = locked(&self.session_grants);
        if let Some(set) = map.get_mut(profile_id) {
            set.remove(tool_id);
            if set.is_empty() {
                map.remove(profile_id);
            }
        }
    }

    pub(crate) fn clear_profile_session_grants(&self, profile_id: &str) {
        locked(&self.session_grants).remove(profile_id);
    }

    pub(crate) fn session_grants_for(&self, profile_id: &str) -> BTreeSet<String> {
        locked(&self.session_grants)
            .get(profile_id)
            .cloned()
            .unwrap_or_default()
    }

    /// Filters `candidates` to ask IDs not yet alerted across sync sources, and
    /// prunes the tracked set to currently open ask IDs.
    pub(crate) fn claim_unalerted_asks<'a>(
        &self,
        open_ids: &BTreeSet<&str>,
        candidates: &[&'a ToolAsk],
    ) -> Vec<&'a ToolAsk> {
        let mut alerted = locked(&self.alerted_asks);
        alerted.retain(|id| open_ids.contains(id.as_str()));
        let mut fresh = Vec::new();
        for ask in candidates {
            if alerted.insert(ask.id.clone()) {
                fresh.push(*ask);
            }
        }
        fresh
    }

    pub(crate) fn prune_alerted_asks(&self, open_asks: &[ToolAsk]) {
        let open_ids: BTreeSet<&str> = open_asks.iter().map(|a| a.id.as_str()).collect();
        locked(&self.alerted_asks).retain(|id| open_ids.contains(id.as_str()));
    }

    #[cfg(test)]
    pub(crate) fn seed_for_tests(&self, cage: Cage, tools: Vec<FoundTool>, scanned_at: u64) {
        *locked(&self.discovery) = Some(DiscoveryCache {
            cage,
            tools,
            scanned_at,
        });
    }
}

pub(crate) const fn to_tool_kind(kind: CustomToolKind) -> ToolKind {
    match kind {
        CustomToolKind::Program => ToolKind::Program,
        CustomToolKind::Library => ToolKind::Library,
        CustomToolKind::Sdk => ToolKind::Sdk,
    }
}

/// Maps the computer's OS cage and the profile's mode to the domain [`Isolation`] cap.
pub(crate) const fn isolation_for(cage: Cage, mode: HostBuildMode) -> Isolation {
    match (mode, cage) {
        (HostBuildMode::Full, _) => Isolation::Uncaged,
        (_, Cage::None) => Isolation::NoCage,
        (_, Cage::Seatbelt | Cage::Bubblewrap) => Isolation::Caged,
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn probe_this_computer() -> DiscoveryCache {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let path = merged_tool_search_path(&home);
    DiscoveryCache {
        cage: detect_cage(),
        tools: discover(&Probe::of_this_computer(&home, &path)),
        scanned_at: now_secs(),
    }
}

/// Resolves enabled programs and read-only cage roots for a profile at boot time.
pub(crate) fn plan_tools_for_profile(
    layout: &Layout,
    profile_id: &ProfileId,
    host_home: &Path,
) -> Result<(Vec<EnabledToolPlan>, Vec<PathBuf>), AppError> {
    let state = FsPermissions::new(layout.clone())
        .load()
        .map_err(|e| AppError::at("load computer tool permissions", e))?;
    let subject = profile_subject(profile_id.as_str());
    let enabled_caps = state.enabled(&subject);
    if enabled_caps.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let discovered = if enabled_caps.iter().any(|c| !c.starts_with("tool:custom/")) {
        let path = merged_tool_search_path(host_home);
        discover(&Probe::of_this_computer(host_home, &path))
    } else {
        Vec::new()
    };
    Ok(enabled_plan_from(&discovered, &state, profile_id))
}

/// Builds `(enabled_tools, read_roots)` from discovered tools, custom tools, and `state`.
pub(crate) fn enabled_plan_from(
    discovered: &[FoundTool],
    state: &PermissionsState,
    profile_id: &ProfileId,
) -> (Vec<EnabledToolPlan>, Vec<PathBuf>) {
    let subject = profile_subject(profile_id.as_str());
    let custom: Vec<(ToolKind, &Path, &str)> = state
        .custom_tools(&subject)
        .iter()
        .map(|ct| {
            (
                to_tool_kind(ct.kind),
                Path::new(ct.path.as_str()),
                ct.name.as_str(),
            )
        })
        .collect();
    let (programs, read_roots) = select_enabled_tools(discovered, &custom, |id| {
        state.get(&subject, &tool_capability(id)).enabled
    });
    let enabled_tools = programs
        .into_iter()
        .map(|tool| EnabledToolPlan {
            id: tool.id,
            name: tool.name,
            program_path: tool.path,
        })
        .collect();
    (enabled_tools, read_roots)
}

pub(crate) fn find_profile(core: &Core, id: &str) -> CommandResult<Profile> {
    core.profile(id)
}

pub(crate) fn is_running_profile(core: &Core, profile: &Profile) -> bool {
    matches!(
        core.runtime.reported_status_for(profile),
        Ok(RuntimeStatus::Running { .. })
    ) || (!profile.location.is_local() && core.runtime.server().has_active_bridge(&profile.id))
}

pub(crate) fn push_tools_if_running(
    core: &Core,
    profile: &Profile,
    discovered: &[FoundTool],
    state: &PermissionsState,
) {
    if !is_running_profile(core, profile) {
        return;
    }
    let (enabled_tools, read_roots) = enabled_plan_from(discovered, state, &profile.id);
    if let Err(e) = core
        .runtime
        .set_computer_tools(&profile.id, &enabled_tools, &read_roots)
    {
        let _ = crate::app_log::append(&core.layout.app_log(), "push computer tools", &e.to_string());
    }
}

pub(crate) fn status_view(
    core: &Core,
    cache: &ToolsCache,
    profile: &Profile,
    snap: &DiscoveryCache,
) -> CommandResult<ComputerToolsStatusView> {
    let state = core.permissions.load()?;
    let subject = profile_subject(profile.id.as_str());
    let running = is_running_profile(core, profile);
    if !running {
        cache.clear_profile_session_grants(profile.id.as_str());
    }
    let session = if running {
        cache.session_grants_for(profile.id.as_str())
    } else {
        BTreeSet::new()
    };
    let isolation = isolation_for(snap.cage, profile.host_build_mode);
    let mut sets = Vec::new();
    for set_id in ToolSetId::ALL {
        let tools: Vec<ComputerToolView> = if set_id == ToolSetId::Custom {
            state
                .custom_tools(&subject)
                .iter()
                .map(|ct| custom_tool_view(ct, &state, &subject, &session, isolation))
                .collect()
        } else {
            snap.tools
                .iter()
                .filter(|t| t.set == set_id)
                .map(|t| found_tool_view(t, &state, &subject, &session, isolation))
                .collect()
        };
        if !tools.is_empty() {
            sets.push(ToolSetView { id: set_id, tools });
        }
    }
    Ok(ComputerToolsStatusView {
        cage: snap.cage,
        sets,
        scanned_at: snap.scanned_at,
    })
}

fn effective_view_grant(
    perm: Permission,
    tool_id: &str,
    session: &BTreeSet<String>,
    isolation: Isolation,
) -> Grant {
    let base = if perm.grant == Grant::Ask && session.contains(tool_id) {
        Grant::Session
    } else {
        perm.grant
    };
    isolation.cap(base)
}

fn found_tool_view(
    tool: &FoundTool,
    state: &PermissionsState,
    subject: &str,
    session: &BTreeSet<String>,
    isolation: Isolation,
) -> ComputerToolView {
    let perm = state.get(subject, &tool_capability(&tool.id));
    ComputerToolView {
        id: tool.id.clone(),
        name: tool.name.clone(),
        kind: tool.kind,
        version: tool.version.clone(),
        path: tool.path.to_string_lossy().into_owned(),
        enabled: perm.enabled,
        grant: effective_view_grant(perm, &tool.id, session, isolation),
        custom: tool.custom,
    }
}

fn custom_tool_view(
    ct: &CustomTool,
    state: &PermissionsState,
    subject: &str,
    session: &BTreeSet<String>,
    isolation: Isolation,
) -> ComputerToolView {
    let perm = state.get(subject, &tool_capability(&ct.id));
    let kind = to_tool_kind(ct.kind);
    let version = custom_tool(kind, Path::new(&ct.path), &ct.name).and_then(|f| f.version);
    ComputerToolView {
        id: ct.id.clone(),
        name: ct.name.clone(),
        kind,
        version,
        path: ct.path.clone(),
        enabled: perm.enabled,
        grant: effective_view_grant(perm, &ct.id, session, isolation),
        custom: true,
    }
}
