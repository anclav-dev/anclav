//! `anclav host-build`: macOS host build bridge (`Restricted` and `Full`, ADR 0030).

use std::collections::BTreeMap;
#[cfg(test)]
use std::fs::Permissions;
use std::path::{Path, PathBuf};

use anclav_app::{
    AppError, EnabledToolPlan, HostBuildApproval, HostBuildOutcome, HostBuildPlan, HostBuildProgram,
    HostBuildService, is_valid_trust_digest,
};
use anclav_domain::{
    CustomToolKind, HostBuildMode, Profile, ProfileId, ProjectError, profile_subject, shown, tool_capability,
};
use anclav_host_build::env::HostEnv;
#[cfg(test)]
use anclav_host_build::{
    LocalFullMac, LocalFullMacConfig, env::ensure_private_scratch_root, runner::DEFAULT_TOOL_SEARCH_PATH,
};
#[cfg(all(test, target_os = "macos"))]
use anclav_host_build::{LocalSandboxedMac, LocalSandboxedMacConfig};
use anclav_host_build::{
    Probe, ToolKind, TrustDecision, discover, evaluate_directory, merged_tool_search_path,
    select_enabled_tools,
};
use anclav_store_fs::{FsPermissions, HOST_BUILD_TRUST_FILE, Layout, PERMISSIONS_FILE};
use anyhow::{Result, anyhow};
use clap::Subcommand;

#[path = "host_build_mode.rs"]
mod mode;
#[path = "host_build_runner.rs"]
mod runner;
use mode::set_mode;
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
        /// Restart the running machine when it takes the mode only that way
        /// (otherwise asked at a terminal; refused without one).
        #[arg(long)]
        restart: bool,
    },
    /// Enable the opt-in sandboxed host build bridge (`restricted` mode) for a local profile.
    Enable {
        profile: String,
        /// As for `mode`.
        #[arg(long)]
        restart: bool,
    },
    /// Disable the host build bridge (`off` mode) for a local profile.
    Disable { profile: String },
    /// Show the host build bridge mode and each project's script approval status.
    Status { profile: String },
    /// Execute a host build command for a synced project according to the profile's mode.
    Run {
        profile: String,
        project: String,
        /// A program among this computer's developer tools (the developer directory's,
        /// `xcrun`, or rustup's), by its plain name.
        program: String,
        /// Arguments passed to the program (put `--` before flags).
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

/// Builds a [`HostBuildPlan`] for an opted-in profile using [`HostEnv::discover`].
pub fn plan_for_profile(
    layout: &Layout,
    profile: &Profile,
) -> std::result::Result<Option<HostBuildPlan>, AppError> {
    if profile.host_build_mode.is_off() {
        return Ok(None);
    }
    let env = HostEnv::discover(layout.home())
        .map_err(|e| AppError::at("discover host build environment", Box::new(e)))?;
    let (enabled_tools, read_roots) = resolve_computer_tools(layout, &profile.id, &env.host_home)?;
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
        permissions_path: layout.home().join(PERMISSIONS_FILE),
        enabled_tools,
        read_roots,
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

fn resolve_computer_tools(
    layout: &Layout,
    profile_id: &ProfileId,
    host_home: &Path,
) -> std::result::Result<(Vec<EnabledToolPlan>, Vec<PathBuf>), AppError> {
    let state = FsPermissions::new(layout.clone())
        .load()
        .map_err(|e| AppError::at("load computer tool permissions", e))?;
    let subject = profile_subject(profile_id.as_str());
    let enabled_caps = state.enabled(&subject);
    if enabled_caps.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let discovered = if enabled_caps.iter().any(|c| !c.starts_with("tool:custom/")) {
        let path_val = merged_tool_search_path(host_home);
        discover(&Probe::of_this_computer(host_home, &path_val))
    } else {
        Vec::new()
    };
    let custom: Vec<(ToolKind, &Path, &str)> = state
        .custom_tools(&subject)
        .iter()
        .map(|ct| {
            let kind = match ct.kind {
                CustomToolKind::Program => ToolKind::Program,
                CustomToolKind::Library => ToolKind::Library,
                CustomToolKind::Sdk => ToolKind::Sdk,
            };
            (kind, Path::new(ct.path.as_str()), ct.name.as_str())
        })
        .collect();
    let (programs, read_roots) = select_enabled_tools(&discovered, &custom, |id| {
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
    Ok((enabled_tools, read_roots))
}

pub fn run(ctx: &Ctx, cmd: HostBuildCmd) -> Result<()> {
    match cmd {
        HostBuildCmd::Mode {
            profile,
            mode,
            restart,
        } => set_mode(ctx, &profile, mode, restart),
        HostBuildCmd::Enable { profile, restart } => {
            set_mode(ctx, &profile, HostBuildMode::Restricted, restart)
        }
        HostBuildCmd::Disable { profile } => set_mode(ctx, &profile, HostBuildMode::Off, false),
        HostBuildCmd::Status { profile } => {
            let pid = ProfileId::try_from(profile.as_str())?;
            print_status(ctx, &pid)
        }
        HostBuildCmd::Run {
            profile,
            project,
            program,
            args,
        } => {
            let pid = ProfileId::try_from(profile.as_str())?;
            let program = HostBuildProgram::try_from(program.as_str())?;
            let outcome = run_for_profile_mode(ctx, &pid, &project, program, args)?;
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

fn run_for_profile_mode(
    ctx: &Ctx,
    pid: &ProfileId,
    project: &str,
    program: HostBuildProgram,
    args: Vec<String>,
) -> Result<HostBuildOutcome> {
    let profile = ctx.profile_service().get(pid)?;
    match profile.host_build_mode {
        HostBuildMode::Off => Err(anyhow!(
            "host build bridge is off for {pid} (enable with `anclav host-build mode {pid} restricted|full`)"
        )),
        HostBuildMode::Restricted => {
            let runner = LocalSandboxedMacAdapter::from_layout(&ctx.layout)?;
            let svc = HostBuildService::new(&ctx.profiles, &ctx.host_build_trust, &runner);
            Ok(svc.run(pid, project, program, args)?)
        }
        HostBuildMode::Full => {
            let runner = LocalFullMacAdapter::from_layout(&ctx.layout)?;
            let svc = HostBuildService::new(&ctx.profiles, &ctx.host_build_trust, &runner);
            Ok(svc.run(pid, project, program, args)?)
        }
    }
}

/// Revokes the stored host-build approval for `(profile, project)`.
pub fn revoke_project(ctx: &Ctx, profile: &ProfileId, project: &str) -> Result<bool> {
    let svc = HostBuildService::new(&ctx.profiles, &ctx.host_build_trust, &NoopRunner);
    Ok(svc.revoke(profile, project)?)
}

/// Revokes all stored host-build approvals and computer-tool permissions belonging to `profile`.
pub fn revoke_profile(ctx: &Ctx, profile: &ProfileId) -> Result<()> {
    let svc = HostBuildService::new(&ctx.profiles, &ctx.host_build_trust, &NoopRunner);
    svc.revoke_profile(profile)?;
    FsPermissions::new(ctx.layout.clone())
        .forget_subject(&profile_subject(profile.as_str()))
        .map_err(anyhow::Error::from_boxed)?;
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
                eprintln!("  - {}", shown(script));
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

fn project_status_line(host_path: &Path, approval: Option<&HostBuildApproval>) -> String {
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

#[cfg(test)]
#[path = "host_build_sandbox_tests.rs"]
mod sandbox_tests;
