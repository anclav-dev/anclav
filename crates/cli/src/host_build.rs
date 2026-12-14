//! `anclav host-build`: macOS host build bridge (`Restricted` and `Full`, ADR 0030).

use std::collections::BTreeMap;
#[cfg(test)]
use std::fs::Permissions;

use anclav_app::{
    AppError, HostBuildApproval, HostBuildOutcome, HostBuildPlan, HostBuildService, HostBuildTool,
    RuntimeStatus, is_valid_trust_digest,
};
use anclav_domain::{EventKind, HostBuildMode, MachineEvent, Profile, ProfileId, ProjectError};
#[cfg(all(test, target_os = "macos"))]
use anclav_host_build::LocalSandboxedMac;
#[cfg(all(test, target_os = "macos"))]
use anclav_host_build::LocalSandboxedMacConfig;
use anclav_host_build::env::HostEnv;
#[cfg(test)]
use anclav_host_build::env::ensure_private_scratch_root;
#[cfg(test)]
use anclav_host_build::runner::DEFAULT_TOOL_SEARCH_PATH;
#[cfg(test)]
use anclav_host_build::{LocalFullMac, LocalFullMacConfig};
use anclav_host_build::{TrustDecision, evaluate_directory};
use anclav_store_fs::{HOST_BUILD_TRUST_FILE, Layout};
use anyhow::{Result, anyhow};
use clap::Subcommand;

#[path = "host_build_runner.rs"]
mod runner;
use runner::{LocalFullMacAdapter, LocalSandboxedMacAdapter, NoopRunner, approval_to_baseline};

use crate::ctx::Ctx;

/// Length of the short digest prefix shown in `anclav host-build status`.
const SHORT_DIGEST_LEN: usize = 8;

#[derive(Debug, Subcommand)]
pub enum HostBuildCmd {
    /// Set the host build bridge mode (`off`, `restricted`, or `full`) for a local profile.
    Mode {
        profile: String,
        /// Mode: `off`, `restricted`, or `full`.
        mode: HostBuildMode,
    },
    /// Enable the opt-in sandboxed host build bridge (`restricted` mode) for a local profile.
    Enable { profile: String },
    /// Disable the host build bridge (`off` mode) for a local profile.
    Disable { profile: String },
    /// Show the host build bridge mode and each project's script approval status.
    Status { profile: String },
    /// Execute a host build command for a synced project according to the profile's mode.
    Run {
        profile: String,
        project: String,
        /// Allowlisted build tool (`cargo`, `swift`, `xcodebuild`, `xcrun`, `codesign`, `open`, `npm`, `pnpm`).
        tool: String,
        /// Arguments passed to the build tool (put `--` before flags).
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Approve a `Script-Gated` build-script digest for a synced project.
    Approve {
        profile: String,
        project: String,
        /// Exact 64-character lowercase hex SHA-256 digest shown by `host-build run`.
        digest: String,
    },
    /// Revoke the stored `Script-Gated` approval for a synced project.
    Revoke { profile: String, project: String },
}

/// Builds a [`HostBuildPlan`] for an opted-in local profile using [`HostEnv::discover`].
pub fn plan_for_profile(
    layout: &Layout,
    profile: &Profile,
) -> std::result::Result<Option<HostBuildPlan>, AppError> {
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

pub fn run(ctx: &Ctx, cmd: HostBuildCmd) -> Result<()> {
    match cmd {
        HostBuildCmd::Mode { profile, mode } => set_mode(ctx, &profile, mode),
        HostBuildCmd::Enable { profile } => set_mode(ctx, &profile, HostBuildMode::Restricted),
        HostBuildCmd::Disable { profile } => set_mode(ctx, &profile, HostBuildMode::Off),
        HostBuildCmd::Status { profile } => {
            let pid = ProfileId::try_from(profile.as_str())?;
            print_status(ctx, &pid)
        }
        HostBuildCmd::Run {
            profile,
            project,
            tool,
            args,
        } => {
            let pid = ProfileId::try_from(profile.as_str())?;
            let tool = HostBuildTool::try_from(tool.as_str())?;
            let outcome = run_for_profile_mode(ctx, &pid, &project, tool, args)?;
            report_outcome(&pid, &project, outcome)
        }
        HostBuildCmd::Approve {
            profile,
            project,
            digest,
        } => {
            let pid = ProfileId::try_from(profile.as_str())?;
            let scripts = verify_and_collect_scripts(ctx, &pid, &project, &digest)?;
            let svc = HostBuildService::new(&ctx.profiles, &ctx.host_build_trust, &NoopRunner);
            let approved = svc.approve(&pid, &project, &digest, scripts)?;
            println!(
                "approved host build digest {} for {}/{}",
                approved.digest, pid, project
            );
            Ok(())
        }
        HostBuildCmd::Revoke { profile, project } => {
            let pid = ProfileId::try_from(profile.as_str())?;
            if revoke_project(ctx, &pid, &project)? {
                println!("revoked host build approval for {pid}/{project}");
            } else {
                println!("no host build approval was recorded for {pid}/{project}");
            }
            Ok(())
        }
    }
}

fn set_mode(ctx: &Ctx, profile: &str, mode: HostBuildMode) -> Result<()> {
    let pid = ProfileId::try_from(profile)?;
    let prev = ctx.profile_service().get(&pid).ok().map(|p| p.host_build_mode);
    let updated = ctx.profile_service().set_host_build_mode(&pid, mode)?;
    let running = matches!(
        ctx.runtime.reported_status_for(&updated),
        Ok(RuntimeStatus::Running { .. })
    );
    if prev != Some(mode) {
        let event = MachineEvent::new(EventKind::HostBuildChanged).fact("mode", mode.as_str());
        let event = if running {
            event.fact("later", "yes")
        } else {
            event
        };
        let _ = ctx.events.record(&pid, event);
    }
    println!("host build bridge mode set to {mode} for {pid}");
    if running && prev != Some(mode) {
        println!("note: {pid} is running; restart it for the new host build bridge mode to take effect");
    }
    Ok(())
}

fn run_for_profile_mode(
    ctx: &Ctx,
    pid: &ProfileId,
    project: &str,
    tool: HostBuildTool,
    args: Vec<String>,
) -> Result<HostBuildOutcome> {
    let profile = ctx.profile_service().get(pid)?;
    if !profile.location.is_local() {
        return Err(AppError::OnServer(pid.clone()).into());
    }
    match profile.host_build_mode {
        HostBuildMode::Off => Err(anyhow!(
            "host build bridge is off for {pid} (enable with `anclav host-build mode {pid} restricted|full`)"
        )),
        HostBuildMode::Restricted => {
            let runner = LocalSandboxedMacAdapter::from_layout(&ctx.layout)?;
            let svc = HostBuildService::new(&ctx.profiles, &ctx.host_build_trust, &runner);
            Ok(svc.run(pid, project, tool, args)?)
        }
        HostBuildMode::Full => {
            let runner = LocalFullMacAdapter::from_layout(&ctx.layout)?;
            let svc = HostBuildService::new(&ctx.profiles, &ctx.host_build_trust, &runner);
            Ok(svc.run(pid, project, tool, args)?)
        }
    }
}

/// Revokes the stored host-build approval for `(profile, project)`.
pub fn revoke_project(ctx: &Ctx, profile: &ProfileId, project: &str) -> Result<bool> {
    let svc = HostBuildService::new(&ctx.profiles, &ctx.host_build_trust, &NoopRunner);
    Ok(svc.revoke(profile, project)?)
}

/// Revokes all stored host-build approvals belonging to `profile`.
pub fn revoke_profile(ctx: &Ctx, profile: &ProfileId) -> Result<()> {
    let svc = HostBuildService::new(&ctx.profiles, &ctx.host_build_trust, &NoopRunner);
    svc.revoke_profile(profile)?;
    Ok(())
}

fn report_outcome(profile: &ProfileId, project: &str, outcome: HostBuildOutcome) -> Result<()> {
    match outcome {
        HostBuildOutcome::Completed {
            exit_code,
            timed_out,
            redacted_stdout,
            redacted_stderr,
            duration_ms,
            stdout_truncated,
            stderr_truncated,
        } => {
            if !redacted_stdout.is_empty() {
                print!("{redacted_stdout}");
            }
            if !redacted_stderr.is_empty() {
                eprint!("{redacted_stderr}");
            }
            if stdout_truncated {
                eprintln!("warning: build stdout was truncated to the output limit");
            }
            if stderr_truncated {
                eprintln!("warning: build stderr was truncated to the output limit");
            }
            if timed_out {
                return Err(anyhow!(
                    "host build timed out after {duration_ms} ms (exit code {exit_code})"
                ));
            }
            if exit_code != 0 {
                return Err(anyhow!(
                    "host build failed with exit code {exit_code} ({duration_ms} ms)"
                ));
            }
            Ok(())
        }
        HostBuildOutcome::NeedsApproval {
            changed_scripts,
            digest,
        } => {
            eprintln!("host build paused (Script-Gated): build-affecting files changed");
            for script in &changed_scripts {
                eprintln!("  - {script}");
            }
            eprintln!("digest: {digest}");
            eprintln!("approve with:");
            eprintln!("  anclav host-build approve {profile} {project} {digest}");
            Err(anyhow!("host build requires approval for digest {digest}"))
        }
    }
}

fn verify_and_collect_scripts(
    ctx: &Ctx,
    profile_id: &ProfileId,
    project_name: &str,
    digest: &str,
) -> Result<BTreeMap<String, String>> {
    if !is_valid_trust_digest(digest) {
        return Err(AppError::InvalidTrustDigest.into());
    }
    let profile = ctx.profile_service().get(profile_id)?;
    if !profile.location.is_local() {
        return Err(AppError::OnServer(profile_id.clone()).into());
    }
    let project = profile
        .projects
        .iter()
        .find(|p| p.name.as_str() == project_name)
        .ok_or_else(|| AppError::Project(ProjectError::NotFound(project_name.to_owned())))?;
    let (snapshot, _) = evaluate_directory(&project.host_path, None)?;
    if snapshot.digest.as_str() != digest {
        return Err(anyhow!(
            "build scripts changed on disk: current digest is {}, does not match {digest}",
            snapshot.digest
        ));
    }
    Ok(snapshot.scripts)
}

fn print_status(ctx: &Ctx, pid: &ProfileId) -> Result<()> {
    let profile = ctx.profile_service().get(pid)?;
    if !profile.location.is_local() {
        return Err(AppError::OnServer(pid.clone()).into());
    }
    println!("host build bridge: {}", profile.host_build_mode);
    if profile.projects.is_empty() {
        println!("projects: none");
        return Ok(());
    }
    let svc = HostBuildService::new(&ctx.profiles, &ctx.host_build_trust, &NoopRunner);
    for project in &profile.projects {
        let approval = svc.approval(pid, project.name.as_str())?;
        let line = project_status_line(&project.host_path, approval.as_ref());
        println!("  {}: {line}", project.name);
    }
    Ok(())
}

fn project_status_line(host_path: &std::path::Path, approval: Option<&HostBuildApproval>) -> String {
    let baseline = approval.and_then(|a| approval_to_baseline(a).ok());
    match evaluate_directory(host_path, baseline.as_ref()) {
        Ok((snapshot, TrustDecision::AutoAllow { digest })) => {
            if snapshot.scripts.is_empty() {
                "no scripts".to_owned()
            } else {
                let short = &digest.as_str()[..SHORT_DIGEST_LEN.min(digest.as_str().len())];
                format!("approved ({short})")
            }
        }
        Ok((
            _snapshot,
            TrustDecision::NeedsApproval {
                changed_scripts,
                digest,
            },
        )) => {
            let short = &digest.as_str()[..SHORT_DIGEST_LEN.min(digest.as_str().len())];
            let n = changed_scripts.len();
            let noun = if n == 1 { "script" } else { "scripts" };
            format!("needs approval ({short}, {n} {noun})")
        }
        Err(_) => "unreadable".to_owned(),
    }
}

#[cfg(test)]
#[path = "host_build_tests.rs"]
mod tests;
