//! Desktop IPC commands and boot-plan wiring for the opt-in sandboxed host build bridge (ADR 0030).

use anclav_app::{
    AdapterError, AppError, HostBuildOutcome, HostBuildPlan, HostBuildRequest, HostBuildRunner,
    HostBuildService, HostBuildTrustStore, is_valid_trust_digest,
};
use anclav_domain::{HostBuildMode, Profile, ProjectError};
use anclav_host_build::env::HostEnv;
use anclav_host_build::{HostBuildError, TrustBaseline, TrustDecision, TrustDigest, evaluate_directory};
use anclav_store_fs::{HOST_BUILD_TRUST_FILE, Layout};
use serde::Serialize;
use tauri::AppHandle;

use crate::core::Core;
use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;
use crate::profiles;
use crate::views::{ProfileDetail, profile_id};

/// Per-project script-approval state shown in the profile's Host Build card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HostBuildProjectState {
    None,
    Approved,
    NeedsApproval,
    Unreadable,
}

/// Trust evaluation of one attached project for the Host Build card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostBuildProjectView {
    pub name: String,
    pub state: HostBuildProjectState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approved_at: Option<u64>,
    pub changed_scripts: Vec<String>,
}

/// Profile-level opt-in flag plus per-project script trust status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostBuildStatusView {
    pub enabled: bool,
    pub mode: HostBuildMode,
    pub projects: Vec<HostBuildProjectView>,
}

/// Stand-in runner for trust-store-only operations (`approve`, `revoke`).
#[derive(Debug)]
struct NoopRunner;

impl HostBuildRunner for NoopRunner {
    fn run(&self, _request: &HostBuildRequest) -> Result<HostBuildOutcome, AdapterError> {
        Err("host build runner is not available for trust-only operations".into())
    }
}

/// Builds a [`HostBuildPlan`] for an opted-in local profile using [`HostEnv::discover`].
pub fn plan_for_profile(layout: &Layout, profile: &Profile) -> Result<Option<HostBuildPlan>, AppError> {
    if !profile.location.is_local() || profile.host_build_mode.is_off() {
        return Ok(None);
    }
    let env = HostEnv::discover(layout.home())
        .map_err(|e| AppError::at("discover host build environment", Box::new(e)))?;
    let projects = profile
        .projects
        .iter()
        .map(|p| (p.name.as_str().to_owned(), p.host_path.clone()))
        .collect();
    Ok(Some(HostBuildPlan {
        enabled: true,
        mode: profile.host_build_mode,
        profile_id: profile.id.to_string(),
        projects,
        trust_store_path: layout.home().join(HOST_BUILD_TRUST_FILE),
        anclav_home: layout.home().to_path_buf(),
        scratch_root: env.scratch_root,
        host_home: env.host_home,
        host_username: env.host_username,
        host_hostname: env.host_hostname,
        extra_readonly_roots: Vec::new(),
        developer_dir: env.developer_dir,
        cargo_home_readonly: env.cargo_home_readonly,
        rustup_home_readonly: env.rustup_home_readonly,
        tool_search_path: (!env.tool_search_path.is_empty()).then_some(env.tool_search_path),
    }))
}

fn status_in_core(core: &Core, id: &str) -> CommandResult<HostBuildStatusView> {
    let profile = core.profile(id)?;
    if !profile.location.is_local() {
        return Err(AppError::OnServer(profile.id).into());
    }
    let mut projects = Vec::with_capacity(profile.projects.len());
    for project in &profile.projects {
        let approval = core
            .host_build_trust
            .get(&profile.id, project.name.as_str())?
            .filter(|a| is_valid_trust_digest(&a.digest));
        let baseline = approval.as_ref().and_then(|a| {
            TrustDigest::parse(a.digest.clone()).map(|digest| TrustBaseline {
                digest,
                scripts: a.scripts.clone(),
            })
        });
        let view = match evaluate_directory(&project.host_path, baseline.as_ref()) {
            Ok((snapshot, TrustDecision::AutoAllow { digest })) => {
                if snapshot.scripts.is_empty() {
                    HostBuildProjectView {
                        name: project.name.as_str().to_owned(),
                        state: HostBuildProjectState::None,
                        digest: None,
                        approved_at: None,
                        changed_scripts: Vec::new(),
                    }
                } else {
                    HostBuildProjectView {
                        name: project.name.as_str().to_owned(),
                        state: HostBuildProjectState::Approved,
                        digest: Some(digest.into_string()),
                        approved_at: approval.map(|a| a.approved_at),
                        changed_scripts: Vec::new(),
                    }
                }
            }
            Ok((
                _snapshot,
                TrustDecision::NeedsApproval {
                    changed_scripts,
                    digest,
                },
            )) => HostBuildProjectView {
                name: project.name.as_str().to_owned(),
                state: HostBuildProjectState::NeedsApproval,
                digest: Some(digest.into_string()),
                approved_at: None,
                changed_scripts,
            },
            Err(_) => HostBuildProjectView {
                name: project.name.as_str().to_owned(),
                state: HostBuildProjectState::Unreadable,
                digest: None,
                approved_at: None,
                changed_scripts: Vec::new(),
            },
        };
        projects.push(view);
    }
    Ok(HostBuildStatusView {
        enabled: profile.host_build_mode.is_enabled(),
        mode: profile.host_build_mode,
        projects,
    })
}

fn approve_in_core(
    core: &Core,
    id: &str,
    project_name: &str,
    expected_digest: &str,
) -> CommandResult<HostBuildStatusView> {
    if !is_valid_trust_digest(expected_digest) {
        return Err(AppError::InvalidTrustDigest.into());
    }
    let profile = core.profile(id)?;
    if !profile.location.is_local() {
        return Err(AppError::OnServer(profile.id).into());
    }
    let project = profile
        .projects
        .iter()
        .find(|p| p.name.as_str() == project_name)
        .ok_or_else(|| AppError::Project(ProjectError::NotFound(project_name.to_owned())))?;
    let (snapshot, _) = evaluate_directory(&project.host_path, None)
        .map_err(|e| CommandError::new(Code::HostBuildScan).with("why", scan_error_why(&e)))?;
    // Reject TOCTOU approval if build scripts changed after the UI scanned them.
    if snapshot.digest.as_str() != expected_digest {
        return Err(CommandError::new(Code::HostBuildTrustDigest).with("why", "changed"));
    }
    let svc = HostBuildService::new(&core.profiles, &core.host_build_trust, &NoopRunner);
    svc.approve(&profile.id, project_name, expected_digest, snapshot.scripts)?;
    status_in_core(core, id)
}

/// Maps host-build scan errors to fixed, path-free categories so raw host paths
/// never reach the UI error or logs.
const fn scan_error_why(err: &HostBuildError) -> &'static str {
    match err {
        HostBuildError::SymlinkEscape { .. } => "symlink",
        HostBuildError::HardlinkRejected { .. } => "hardlink",
        HostBuildError::SpecialFileRejected { .. } => "specialFile",
        HostBuildError::InvalidPath { .. } => "invalidPath",
        HostBuildError::Io { .. }
        | HostBuildError::InvalidSandboxPath { .. }
        | HostBuildError::UnsupportedTool { .. }
        | HostBuildError::InvalidArgument { .. }
        | HostBuildError::SnapshotFailed { .. }
        | HostBuildError::SandboxNotAvailable { .. }
        | HostBuildError::RequiresFullMode { .. }
        | HostBuildError::PolicyDenied { .. } => "unreadable",
    }
}

fn revoke_in_core(core: &Core, id: &str, project_name: &str) -> CommandResult<HostBuildStatusView> {
    let profile = core.profile(id)?;
    if !profile.location.is_local() {
        return Err(AppError::OnServer(profile.id).into());
    }
    let svc = HostBuildService::new(&core.profiles, &core.host_build_trust, &NoopRunner);
    svc.revoke(&profile.id, project_name)?;
    status_in_core(core, id)
}

fn set_mode_in_core(core: &Core, id: &str, mode: HostBuildMode) -> CommandResult<(Profile, bool)> {
    let pid = profile_id(id)?;
    let prev = core.profile_service().get(&pid).ok().map(|p| p.host_build_mode);
    let profile = core.profile_service().set_host_build_mode(&pid, mode)?;
    Ok((profile, prev != Some(mode)))
}

#[tauri::command]
pub async fn set_host_build_enabled(
    app: AppHandle,
    id: String,
    enabled: bool,
) -> CommandResult<ProfileDetail> {
    let mode = if enabled {
        HostBuildMode::Restricted
    } else {
        HostBuildMode::Off
    };
    set_host_build_mode(app, id, mode).await
}

#[tauri::command]
pub async fn set_host_build_mode(
    app: AppHandle,
    id: String,
    mode: HostBuildMode,
) -> CommandResult<ProfileDetail> {
    off_main::run(app, move |app, shared| {
        let (profile, changed) = set_mode_in_core(&shared.core, &id, mode)?;
        if changed {
            crate::events::host_build_changed(app, &shared.core, &profile);
        }
        profiles::changed(app, shared, &profile.id);
        profiles::detail(shared, &profile)
    })
    .await
}

#[tauri::command]
pub async fn host_build_status(app: AppHandle, id: String) -> CommandResult<HostBuildStatusView> {
    off_main::run(app, move |_, shared| status_in_core(&shared.core, &id)).await
}

#[tauri::command]
pub async fn approve_host_build(
    app: AppHandle,
    id: String,
    project: String,
    digest: String,
) -> CommandResult<HostBuildStatusView> {
    off_main::run(app, move |_, shared| {
        approve_in_core(&shared.core, &id, &project, &digest)
    })
    .await
}

#[tauri::command]
pub async fn revoke_host_build(
    app: AppHandle,
    id: String,
    project: String,
) -> CommandResult<HostBuildStatusView> {
    off_main::run(app, move |_, shared| revoke_in_core(&shared.core, &id, &project)).await
}

#[cfg(test)]
#[path = "host_build_tests.rs"]
mod tests;
