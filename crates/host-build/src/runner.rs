//! Phase 1 `LocalSandboxedMac` offline runner ([ADR 0030]).
//!
//! Runs one of the computer's developer tools ([`DeveloperTools`]) inside
//! `/usr/bin/sandbox-exec` over an isolated APFS copy-on-write project snapshot
//! with the general argument rules ([`crate::args`]), snapshot-first
//! `Script-Gated` enforcement, a scrubbed environment,
//! process-group cleanup, wall-clock timeout, bounded output capture, and privacy
//! redaction.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use crate::args::{validate_args, validate_args_before_cwd};
use crate::cargo_home::find_lock;
use crate::error::HostBuildError;
use crate::full_runner::resolve_cwd_inside_root;
use crate::policy::{TrustDecision, evaluate_directory};
use crate::port::{BuildOutcome, BuildRequest, BuildRunner, MAX_OUTPUT_BYTES_LIMIT, MAX_TIMEOUT};
use crate::redact::{LogRedactor, RedactConfig};
use crate::runner_env::{apply_scrubbed_env, developer_root};
use crate::runner_place::Place;
use crate::runner_place_record::{PLACE_RECORDS, RUNS, sweep_stale_places};
use crate::runner_proc::{Limits, ToolchainLinks, run_captured_command};
use crate::seatbelt::{SeatbeltConfig, generate_profile};
use crate::snapshot::{ProjectSnapshot, create_snapshot, validate_project_name};
use crate::tools::{DeveloperTools, Program};

/// Default path to macOS Seatbelt CLI.
pub const DEFAULT_SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";
/// Default scrubbed `PATH` a build's own programs search (not what the machine may run:
/// that is [`DeveloperTools`]).
pub const DEFAULT_TOOL_SEARCH_PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin";

/// Configuration for [`LocalSandboxedMac`].
///
/// `Script-Gated` policy enforcement is always enabled and cannot be disabled.
#[derive(Debug, Clone)]
pub struct LocalSandboxedMacConfig {
    pub scratch_root: PathBuf,
    pub host_home: PathBuf,
    pub host_username: String,
    pub host_hostname: String,
    pub anclav_home: Option<PathBuf>,
    pub extra_readonly_roots: Vec<PathBuf>,
    pub tool_search_path: String,
    pub developer_dir: Option<PathBuf>,
    pub cargo_home_readonly: Option<PathBuf>,
    pub rustup_home_readonly: Option<PathBuf>,
    /// More folders whose programs count as developer tools (readable and runnable
    /// in the sandbox too). Empty unless the person configured a toolchain of theirs.
    pub tool_dirs: Vec<PathBuf>,
    pub sandbox_exec_path: PathBuf,
}

impl LocalSandboxedMacConfig {
    /// Creates a baseline configuration with strict offline sandbox defaults.
    pub fn new(
        scratch_root: PathBuf,
        host_home: PathBuf,
        host_username: String,
        host_hostname: String,
    ) -> Self {
        Self {
            scratch_root,
            host_home,
            host_username,
            host_hostname,
            anclav_home: None,
            extra_readonly_roots: Vec::new(),
            tool_search_path: DEFAULT_TOOL_SEARCH_PATH.to_owned(),
            developer_dir: None,
            cargo_home_readonly: None,
            rustup_home_readonly: None,
            tool_dirs: Vec::new(),
            sandbox_exec_path: PathBuf::from(DEFAULT_SANDBOX_EXEC),
        }
    }

    /// The developer tools this configuration lets the machine run.
    pub fn developer_tools(&self) -> DeveloperTools {
        developer_tools(
            self.developer_dir.as_deref(),
            self.cargo_home_readonly.as_deref(),
            &self.tool_dirs,
        )
    }
}

/// The developer tools of `developer_dir`, `cargo_home` and the extra `tool_dirs`.
pub(crate) fn developer_tools(
    developer_dir: Option<&Path>,
    cargo_home: Option<&Path>,
    tool_dirs: &[PathBuf],
) -> DeveloperTools {
    tool_dirs
        .iter()
        .fold(DeveloperTools::new(developer_dir, cargo_home), |tools, dir| {
            tools.with_dir(dir)
        })
}

/// The developer tool `name`, or why there is none.
pub(crate) fn find_program(tools: &DeveloperTools, name: &str) -> Result<Program, HostBuildError> {
    tools.find(name).ok_or_else(|| HostBuildError::UnsupportedTool {
        tool: name.to_owned(),
    })
}

/// Phase 1 macOS host build runner using APFS copy-on-write snapshots and offline Seatbelt.
#[derive(Debug, Clone)]
pub struct LocalSandboxedMac {
    config: LocalSandboxedMacConfig,
    /// The bridge's own place, made at the first run ([`Place`]).
    place: Arc<Mutex<Option<Place>>>,
}

impl LocalSandboxedMac {
    /// Constructs a new local sandboxed macOS build runner. A bridge starts with
    /// it, so the places a crashed VMM left are swept now ([`sweep_stale_places`]).
    pub fn new(config: LocalSandboxedMacConfig) -> Self {
        if let Some(ref home) = config.anclav_home {
            sweep_stale_places(&home.join(PLACE_RECORDS), &config.scratch_root);
        }
        Self {
            config,
            place: Arc::new(Mutex::new(None)),
        }
    }

    /// The configuration as a build sees it (every developer-tool folder or file
    /// in the person's home replaced by its clone in the bridge's place), the
    /// views of rustup's toolchains and proxies when `rust`, the place's work
    /// folder and its root.
    fn prepare(&self, rust: bool) -> Result<Prepared, HostBuildError> {
        let mut guard = self
            .place
            .lock()
            .map_err(|_| HostBuildError::io("hold the bridge's place", std::io::Error::other("poisoned")))?;
        if guard.is_none() {
            let records = self.config.anclav_home.as_ref().map(|h| h.join(PLACE_RECORDS));
            *guard = Some(Place::new(&self.config.scratch_root, records.as_deref())?);
        }
        let Some(place) = guard.as_mut() else {
            return Err(HostBuildError::io(
                "hold the bridge's place",
                std::io::Error::other("missing"),
            ));
        };
        let (cfg, seen) = place.seen_config(&self.config, rust)?;
        Ok(Prepared {
            cfg,
            seen,
            work: place.work(),
            root: place.root().to_path_buf(),
        })
    }
}

/// What [`LocalSandboxedMac::prepare`] gives a run.
struct Prepared {
    cfg: LocalSandboxedMacConfig,
    seen: BTreeMap<PathBuf, PathBuf>,
    work: PathBuf,
    root: PathBuf,
}

impl BuildRunner for LocalSandboxedMac {
    fn run(&self, request: &BuildRequest) -> Result<BuildOutcome, HostBuildError> {
        validate_request(request)?;
        let rust = find_program(&self.config.developer_tools(), &request.program)?.rust_toolchain;
        let Prepared {
            cfg,
            seen,
            work,
            root,
        } = self.prepare(rust)?;
        let program = find_program(&cfg.developer_tools(), &request.program)?;

        if !cfg.sandbox_exec_path.is_file() {
            return Err(HostBuildError::SandboxNotAvailable {
                path: cfg.sandbox_exec_path.clone(),
            });
        }

        let canonical_project = fs::canonicalize(&request.project_dir)
            .map_err(|e| HostBuildError::io("canonicalize request project_dir", e))?;

        // Create the isolated snapshot FIRST and evaluate `Script-Gated` policy
        // against that immutable snapshot to eliminate live-tree TOCTOU races.
        let snapshot = create_snapshot(&canonical_project, &work, &request.project_name)?;
        // The climb rule counts from where the program really runs (links resolved).
        let effective_cwd = resolve_cwd_inside_root(snapshot.snapshot_dir(), request.cwd_rel.as_deref())?;
        validate_args(
            &request.args,
            effective_cwd.strip_prefix(snapshot.snapshot_dir()).ok(),
        )?;
        let (_, decision) = evaluate_directory(snapshot.snapshot_dir(), request.approved_baseline.as_ref())?;
        if let TrustDecision::NeedsApproval {
            changed_scripts,
            digest,
        } = decision
        {
            return Err(HostBuildError::PolicyDenied {
                digest: digest.into_string(),
                changed_scripts,
            });
        }

        let canonical_home = canonicalize_if_exists(&cfg.host_home);
        let seen_as = |p: &Path| seen.get(p).cloned().unwrap_or_else(|| p.to_path_buf());
        let toolchain = if program.rust_toolchain {
            let lock = find_lock(snapshot.snapshot_dir(), &effective_cwd);
            let own_home = snapshot.scratch_home().join(".cargo");
            let own_rustup = snapshot.scratch_home().join(".rustup");
            ToolchainLinks::stage(
                snapshot.work_root(),
                (cfg.cargo_home_readonly.as_deref()).map(|real| (real, own_home.as_path(), &lock)),
                (cfg.rustup_home_readonly.as_deref()).map(|real| (real, own_rustup.as_path())),
                &seen_as,
            )?
        } else {
            ToolchainLinks::default()
        };
        let profile_path = write_sandbox_profile(&cfg, &snapshot, &canonical_home, &toolchain)?;
        let exec_tool_bin = toolchain.scrub_tool_bin(&program.path);
        let mut cmd = build_sandbox_command(
            &cfg,
            &profile_path,
            &exec_tool_bin,
            request,
            &snapshot,
            &effective_cwd,
            &toolchain,
        );

        let cap = request.max_output_bytes.min(MAX_OUTPUT_BYTES_LIMIT);
        // Each run's process group is noted in the place: a sweep after a crash
        // ends what the run left by it.
        let runs = root.join(RUNS);
        let limits = Limits {
            timeout: request.timeout,
            stop: request.stop.as_deref(),
            note_group: Some(&runs),
        };
        let run = run_captured_command(&mut cmd, &limits, cap)?.unless_stopped()?;

        let redactor = LogRedactor::new(&RedactConfig {
            project_name: request.project_name.clone(),
            host_project_dir: canonical_project,
            snapshot_dir: Some(snapshot.snapshot_dir().to_path_buf()),
            scratch_home: Some(snapshot.scratch_home().to_path_buf()),
            scratch_tmp: Some(snapshot.scratch_tmp().to_path_buf()),
            work_root: Some(snapshot.work_root().to_path_buf()),
            scratch_root: Some(root),
            host_home: canonical_home,
            host_username: cfg.host_username.clone(),
            host_hostname: cfg.host_hostname.clone(),
        });

        Ok(BuildOutcome {
            exit_code: run.exit_code,
            timed_out: run.timed_out(),
            redacted_stdout: redactor.redact_captured_output(&run.stdout, run.stdout_truncated),
            redacted_stderr: redactor.redact_captured_output(&run.stderr, run.stderr_truncated),
            duration_ms: run.duration_ms,
            stdout_truncated: run.stdout_truncated,
            stderr_truncated: run.stderr_truncated,
        })
    }
}

fn write_sandbox_profile(
    cfg: &LocalSandboxedMacConfig,
    snapshot: &ProjectSnapshot,
    canonical_home: &Path,
    toolchain: &ToolchainLinks,
) -> Result<PathBuf, HostBuildError> {
    let profile_text = generate_profile(&SeatbeltConfig {
        snapshot_dir: snapshot.snapshot_dir().to_path_buf(),
        scratch_home: snapshot.scratch_home().to_path_buf(),
        scratch_tmp: snapshot.scratch_tmp().to_path_buf(),
        real_home: canonical_home.to_path_buf(),
        anclav_home: cfg.anclav_home.as_deref().map(canonicalize_if_exists),
        extra_readonly_roots: collect_readonly_roots(cfg, toolchain),
    })?;
    let profile_path = snapshot.work_root().join("profile.sb");
    fs::write(&profile_path, profile_text).map_err(|e| HostBuildError::io("write Seatbelt profile", e))?;
    Ok(profile_path)
}

fn build_sandbox_command(
    cfg: &LocalSandboxedMacConfig,
    profile_path: &Path,
    tool_bin: &Path,
    request: &BuildRequest,
    snapshot: &ProjectSnapshot,
    effective_cwd: &Path,
    toolchain: &ToolchainLinks,
) -> Command {
    let mut cmd = Command::new(&cfg.sandbox_exec_path);
    cmd.arg("-f")
        .arg(profile_path)
        .arg(tool_bin)
        .args(&request.args)
        .current_dir(effective_cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // Isolate into its own process group so all forked grandchildren can
        // be killed atomically on timeout or normal child exit.
        .process_group(0);
    apply_scrubbed_env(&mut cmd, cfg, snapshot, &request.project_name, toolchain);
    cmd
}

fn validate_request(req: &BuildRequest) -> Result<(), HostBuildError> {
    validate_project_name(&req.project_name)?;
    validate_args_before_cwd(&req.args)?;
    if req.timeout.is_zero() || req.timeout > MAX_TIMEOUT {
        return Err(HostBuildError::InvalidArgument {
            arg: format!("{}s", req.timeout.as_secs()),
            reason: "timeout must be between 1s and 1800s",
        });
    }
    Ok(())
}

pub(crate) fn canonicalize_if_exists(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

pub(crate) fn collect_readonly_roots(
    cfg: &LocalSandboxedMacConfig,
    toolchain: &ToolchainLinks,
) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = cfg
        .extra_readonly_roots
        .iter()
        .chain(&cfg.tool_dirs)
        .map(|p| canonicalize_if_exists(p))
        .collect();

    if let Some(ref dev) = cfg.developer_dir {
        roots.push(developer_root(&canonicalize_if_exists(dev)));
    }
    // Staged only for the Rust toolchain's programs ([`ToolchainLinks::stage`]).
    if let Some(ref tc) = toolchain.root {
        roots.push(canonicalize_if_exists(tc));
    }
    if let Some(ref toolchains) = toolchain.toolchains {
        roots.push(canonicalize_if_exists(toolchains));
    }
    // Of the person's cargo home only the rustup proxies, by exact file: the
    // build's crates are in its own cargo home ([`crate::cargo_home`]).
    roots.extend(toolchain.proxies.iter().cloned());

    roots.sort();
    roots.dedup();
    roots
}

#[cfg(test)]
#[path = "runner_tests.rs"]
mod tests;
