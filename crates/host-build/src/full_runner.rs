//! Full host bridge runner (`LocalFullMac`, ADR 0030).
//!
//! Opt-in per local profile: runs the computer's developer tools
//! ([`DeveloperTools`]) directly in the profile's synced project directory on this
//! computer without Seatbelt or `Script-Gated` pauses.
//!
//! What it runs, runs as the person: with their files, passwords and network
//! (their real address, outside the profile's exit). The argument rules
//! ([`crate::args`]) are the same as in the sandbox and only catch mistakes: a
//! developer tool can start any program (`xcrun sh …`, a build phase). Each run
//! has its own process group; the group and every descendant still followed
//! ([`crate::runner_tree`]) are killed at its end, on timeout and when the bridge
//! is turned off. Output is capped at 512 KiB per stream and redacted of the
//! host's identity before it goes back to the guest.

use std::fs;
use std::os::unix::process::CommandExt;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

use crate::args::{validate_args, validate_args_before_cwd};
use crate::error::HostBuildError;
use crate::policy::path_enters_skipped_dir;
use crate::port::{BuildOutcome, BuildRequest, BuildRunner, MAX_TIMEOUT};
use crate::redact::{LogRedactor, RedactConfig};
use crate::runner::{DEFAULT_TOOL_SEARCH_PATH, developer_tools, find_program};
use crate::runner_proc::{Limits, run_captured_command};
use crate::runner_run::enabled_program;
use crate::snapshot::validate_project_name;
use crate::tools::DeveloperTools;

/// Hard per-stream output cap for Full host bridge invocations (512 KiB).
pub const FULL_MAX_OUTPUT_BYTES: usize = 512 * 1024;

/// Configuration for [`LocalFullMac`].
#[derive(Debug, Clone)]
pub struct LocalFullMacConfig {
    pub host_home: PathBuf,
    pub host_username: String,
    pub host_hostname: String,
    pub tool_search_path: String,
    pub developer_dir: Option<PathBuf>,
    /// The person's cargo home, whose rustup programs count as developer tools.
    pub cargo_home: Option<PathBuf>,
    /// More folders whose programs count as developer tools.
    pub tool_dirs: Vec<PathBuf>,
}

impl LocalFullMacConfig {
    /// Creates a baseline configuration for direct host execution in Full mode.
    pub fn new(host_home: PathBuf, host_username: String, host_hostname: String) -> Self {
        Self {
            host_home,
            host_username,
            host_hostname,
            tool_search_path: DEFAULT_TOOL_SEARCH_PATH.to_owned(),
            developer_dir: None,
            cargo_home: None,
            tool_dirs: Vec::new(),
        }
    }

    /// The developer tools this configuration lets the machine run.
    pub fn developer_tools(&self) -> DeveloperTools {
        developer_tools(
            self.developer_dir.as_deref(),
            self.cargo_home.as_deref(),
            &self.tool_dirs,
        )
    }
}

/// Direct local macOS host bridge runner for `HostBuildMode::Full`.
#[derive(Debug, Clone)]
pub struct LocalFullMac {
    config: LocalFullMacConfig,
}

impl LocalFullMac {
    /// Constructs a new Full-mode macOS host bridge runner.
    pub fn new(config: LocalFullMacConfig) -> Self {
        Self { config }
    }

    /// Builds the child [`Command`] with the explicit host environment developer
    /// tools need, even when `anclav-vmm` itself starts with a cleared environment.
    pub(crate) fn build_command(
        &self,
        tool_bin: &Path,
        exec_args: &[String],
        effective_cwd: &Path,
    ) -> Command {
        let tmpdir = resolve_tmpdir();
        let canonical_home = canonicalize_if_exists(&self.config.host_home);
        let mut cmd = Command::new(tool_bin);
        cmd.env_clear()
            .args(exec_args)
            .current_dir(effective_cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0);
        if !self.config.tool_search_path.is_empty() {
            cmd.env("PATH", &self.config.tool_search_path);
        }
        if !self.config.host_home.as_os_str().is_empty() {
            cmd.env("HOME", &canonical_home);
            let cargo_home = canonical_home.join(".cargo");
            if cargo_home.is_dir() {
                cmd.env("CARGO_HOME", &cargo_home);
            }
            let rustup_home = canonical_home.join(".rustup");
            if rustup_home.is_dir() {
                cmd.env("RUSTUP_HOME", &rustup_home);
            }
        }
        if !self.config.host_username.is_empty() {
            cmd.env("USER", &self.config.host_username);
            cmd.env("LOGNAME", &self.config.host_username);
        }
        cmd.env("TMPDIR", &tmpdir);
        if let Some(ref dev_dir) = self.config.developer_dir {
            cmd.env("DEVELOPER_DIR", canonicalize_if_exists(dev_dir));
        }
        cmd
    }
}

impl BuildRunner for LocalFullMac {
    fn run(&self, request: &BuildRequest) -> Result<BuildOutcome, HostBuildError> {
        validate_project_name(&request.project_name)?;
        validate_args_before_cwd(&request.args)?;
        if request.timeout.is_zero() || request.timeout > MAX_TIMEOUT {
            return Err(HostBuildError::InvalidArgument {
                arg: format!("{}s", request.timeout.as_secs()),
                reason: "timeout must be between 1s and 1800s",
            });
        }

        let canonical_project = validate_project_root(&request.project_dir)?;
        let effective_cwd = resolve_cwd_inside_root(&canonical_project, request.cwd_rel.as_deref())?;
        // The climb rule counts from where the program really runs (links resolved).
        validate_args(&request.args, effective_cwd.strip_prefix(&canonical_project).ok())?;
        let program = match request.program_path {
            None => find_program(&self.config.developer_tools(), &request.program)?,
            Some(ref path) => enabled_program(path, &request.program, self.config.cargo_home.as_deref())?,
        };
        let mut cmd = self.build_command(&program.path, &request.args, &effective_cwd);

        let cap = request.max_output_bytes.min(FULL_MAX_OUTPUT_BYTES);
        let limits = Limits {
            timeout: request.timeout,
            stop: request.stop.as_deref(),
            note_group: None,
        };
        let run = run_captured_command(&mut cmd, &limits, cap)?.unless_stopped()?;

        let canonical_home = canonicalize_if_exists(&self.config.host_home);
        let redactor = LogRedactor::new(&RedactConfig {
            project_name: request.project_name.clone(),
            host_project_dir: canonical_project,
            snapshot_dir: None,
            scratch_home: None,
            scratch_tmp: None,
            work_root: None,
            scratch_root: None,
            host_home: canonical_home,
            host_username: self.config.host_username.clone(),
            host_hostname: self.config.host_hostname.clone(),
        });

        Ok(BuildOutcome {
            exit_code: run.exit_code,
            timed_out: run.timed_out(),
            redacted_stdout: redactor.redact_captured_output(&run.stdout, run.stdout_truncated),
            redacted_stderr: redactor.redact_captured_output(&run.stderr, run.stderr_truncated),
            duration_ms: run.duration_ms,
            stdout_truncated: run.stdout_truncated,
            stderr_truncated: run.stderr_truncated,
            landlock: None,
        })
    }
}

/// Validates that `project_dir` exists, is a real directory (not a symlink),
/// and returns its canonical path.
pub(crate) fn validate_project_root(project_dir: &Path) -> Result<PathBuf, HostBuildError> {
    let meta = fs::symlink_metadata(project_dir).map_err(|_| HostBuildError::InvalidPath {
        path: project_dir.to_path_buf(),
        reason: "project directory does not exist",
    })?;
    if meta.file_type().is_symlink() {
        let target = fs::read_link(project_dir).unwrap_or_else(|_| project_dir.to_path_buf());
        return Err(HostBuildError::SymlinkEscape {
            link: project_dir.to_path_buf(),
            target,
        });
    }
    if !meta.file_type().is_dir() {
        return Err(HostBuildError::InvalidPath {
            path: project_dir.to_path_buf(),
            reason: "project root must be a directory",
        });
    }
    fs::canonicalize(project_dir).map_err(|e| HostBuildError::io("canonicalize project directory", e))
}

/// Resolves an optional relative `cwd_rel` inside `canonical_root`, rejecting
/// absolute paths, `..` traversal, missing directories, and symlink escapes.
pub(crate) fn resolve_cwd_inside_root(
    canonical_root: &Path,
    cwd_rel: Option<&Path>,
) -> Result<PathBuf, HostBuildError> {
    let Some(rel) = cwd_rel else {
        return Ok(canonical_root.to_path_buf());
    };
    let raw = rel.to_str().ok_or_else(|| HostBuildError::InvalidPath {
        path: rel.to_path_buf(),
        reason: "cwd_rel must be valid UTF-8",
    })?;
    if raw.is_empty() || raw.contains('\\') || raw.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err(HostBuildError::InvalidPath {
            path: rel.to_path_buf(),
            reason: "cwd_rel must be a clean relative path",
        });
    }
    if rel.is_absolute()
        || rel.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(HostBuildError::InvalidPath {
            path: rel.to_path_buf(),
            reason: "cwd_rel must stay inside project root",
        });
    }
    if path_enters_skipped_dir(raw) {
        return Err(HostBuildError::InvalidPath {
            path: rel.to_path_buf(),
            reason: "cwd_rel must not enter skipped build/VCS or node_modules directory",
        });
    }
    let joined = canonical_root.join(rel);
    let canonical = fs::canonicalize(&joined).map_err(|_| HostBuildError::InvalidPath {
        path: rel.to_path_buf(),
        reason: "cwd_rel directory does not exist",
    })?;
    let Ok(canon_rel) = canonical.strip_prefix(canonical_root) else {
        return Err(HostBuildError::SymlinkEscape {
            link: joined,
            target: canonical,
        });
    };
    if path_enters_skipped_dir(&canon_rel.to_string_lossy()) {
        return Err(HostBuildError::InvalidPath {
            path: rel.to_path_buf(),
            reason: "cwd_rel must not resolve into skipped build/VCS or node_modules directory",
        });
    }
    if !canonical.is_dir() {
        return Err(HostBuildError::InvalidPath {
            path: rel.to_path_buf(),
            reason: "cwd_rel must be a directory",
        });
    }
    Ok(canonical)
}

fn canonicalize_if_exists(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn resolve_tmpdir() -> PathBuf {
    if let Some(dir) = std::env::var_os("TMPDIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
    {
        return dir;
    }
    let fallback = std::env::temp_dir();
    if !fallback.as_os_str().is_empty() && fallback.is_dir() {
        fallback
    } else {
        PathBuf::from("/tmp")
    }
}

#[cfg(test)]
#[path = "full_runner_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "full_runner_end_tests.rs"]
mod end_tests;
