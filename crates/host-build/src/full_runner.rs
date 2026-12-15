//! Full host bridge runner (`LocalFullMac`, ADR 0030).
//!
//! Opt-in per local profile: executes allowlisted macOS tools directly in the
//! profile's synced project directory on this computer without Seatbelt or
//! `Script-Gated` pauses, enabling Xcode, iOS Simulator, `xcrun`, `codesign`,
//! and launching built `.app` bundles inside the project.
//!
//! Always runs tools directly via `Command::new` (never `sh -c`), isolates each
//! invocation in its own process group (`process_group(0)`) with hard timeout
//! and process-group kill on timeout/drop, caps stdout/stderr at 512 KiB per
//! stream, enforces strict project-root containment on `cwd_rel` and `open`
//! targets, and redacts host identity before returning output to the guest.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Instant;

use crate::args_mac::validate_full_tool_args;
use crate::error::HostBuildError;
use crate::policy::path_enters_skipped_dir;
use crate::port::{BuildOutcome, BuildRequest, BuildRunner, BuildTool, MAX_TIMEOUT};
use crate::redact::{LogRedactor, RedactConfig};
use crate::runner::DEFAULT_TOOL_SEARCH_PATH;
use crate::runner_proc::{
    ProcessGroupGuard, join_reader, kill_child_process_group, read_bounded, wait_with_timeout,
};
use crate::snapshot::validate_project_name;

/// Hard per-stream output cap for Full host bridge invocations (512 KiB).
pub const FULL_MAX_OUTPUT_BYTES: usize = 512 * 1024;
/// Standard exit code reported when a command exceeds its timeout.
const TIMEOUT_EXIT_CODE: i32 = 124;
/// Fallback exit code when a process terminates via signal without an exit code.
const SIGNAL_FALLBACK_EXIT_CODE: i32 = 137;
/// Executable permission bitmask required on resolved tool binaries.
const EXEC_BIT_MASK: u32 = 0o111;

/// Configuration for [`LocalFullMac`].
#[derive(Debug, Clone)]
pub struct LocalFullMacConfig {
    pub host_home: PathBuf,
    pub host_username: String,
    pub host_hostname: String,
    pub tool_search_path: String,
    pub developer_dir: Option<PathBuf>,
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
        }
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

    /// Builds the child [`Command`] with the explicit host environment required
    /// by `cargo`, `rustup`, `xcodebuild`, `xcrun simctl`, `codesign`, and `npm`
    /// even when `anclav-vmm` itself starts with a cleared environment.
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
        validate_full_tool_args(request.tool, &request.args)?;
        if request.timeout.is_zero() || request.timeout > MAX_TIMEOUT {
            return Err(HostBuildError::InvalidArgument {
                arg: format!("{}s", request.timeout.as_secs()),
                reason: "timeout must be between 1s and 1800s",
            });
        }

        let canonical_project = validate_project_root(&request.project_dir)?;
        let effective_cwd = resolve_cwd_inside_root(&canonical_project, request.cwd_rel.as_deref())?;
        let exec_args = if request.tool == BuildTool::Open {
            resolve_open_args_on_disk(&canonical_project, &effective_cwd, &request.args)?
        } else {
            request.args.clone()
        };

        let tool_bin = resolve_tool_in_path(&self.config.tool_search_path, request.tool)?;
        let mut cmd = self.build_command(&tool_bin, &exec_args, &effective_cwd);

        let started = Instant::now();
        let mut child = cmd
            .spawn()
            .map_err(|e| HostBuildError::io("spawn full host build command", e))?;
        let child_pid = child.id();
        let mut pg_guard = ProcessGroupGuard::new(child_pid);

        let cap = request.max_output_bytes.min(FULL_MAX_OUTPUT_BYTES);
        let stdout_handle = child
            .stdout
            .take()
            .map(|pipe| thread::spawn(move || read_bounded(pipe, cap)));
        let stderr_handle = child
            .stderr
            .take()
            .map(|pipe| thread::spawn(move || read_bounded(pipe, cap)));

        let (status, timed_out) = wait_with_timeout(&mut child, child_pid, request.timeout)?;
        kill_child_process_group(child_pid);
        pg_guard.disarm();
        let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

        let (raw_stdout, stdout_truncated) = join_reader(stdout_handle);
        let (raw_stderr, stderr_truncated) = join_reader(stderr_handle);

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

        let exit_code = if timed_out {
            TIMEOUT_EXIT_CODE
        } else {
            status.and_then(|s| s.code()).unwrap_or(SIGNAL_FALLBACK_EXIT_CODE)
        };

        Ok(BuildOutcome {
            exit_code,
            timed_out,
            redacted_stdout: redactor.redact_captured_output(&raw_stdout, stdout_truncated),
            redacted_stderr: redactor.redact_captured_output(&raw_stderr, stderr_truncated),
            duration_ms,
            stdout_truncated,
            stderr_truncated,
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

/// Resolves every positional target of `open` to its verified canonical absolute path
/// inside `canonical_root`, so `/usr/bin/open` never interprets a relative filename as a URL.
fn resolve_open_args_on_disk(
    canonical_root: &Path,
    effective_cwd: &Path,
    args: &[String],
) -> Result<Vec<String>, HostBuildError> {
    let mut resolved = Vec::with_capacity(args.len());
    let mut after_sep = false;
    for arg in args {
        if !after_sep && arg == "--" {
            after_sep = true;
            resolved.push(arg.clone());
            continue;
        }
        if !after_sep && arg.starts_with('-') {
            resolved.push(arg.clone());
            continue;
        }
        let candidate = effective_cwd.join(arg);
        let canonical = fs::canonicalize(&candidate).map_err(|_| HostBuildError::InvalidArgument {
            arg: arg.clone(),
            reason: "open target does not exist inside project",
        })?;
        if !canonical.starts_with(canonical_root) {
            return Err(HostBuildError::SymlinkEscape {
                link: candidate,
                target: canonical,
            });
        }
        resolved.push(canonical.to_string_lossy().into_owned());
    }
    Ok(resolved)
}

pub(crate) fn resolve_tool_in_path(search_path: &str, tool: BuildTool) -> Result<PathBuf, HostBuildError> {
    let bin = tool.as_binary_name();
    for dir in search_path.split(':') {
        if dir.is_empty() {
            continue;
        }
        let candidate = Path::new(dir).join(bin);
        if let Ok(meta) = fs::metadata(&candidate)
            && meta.is_file()
            && (meta.permissions().mode() & EXEC_BIT_MASK) != 0
        {
            return Ok(candidate);
        }
    }
    Err(HostBuildError::UnsupportedTool { tool: bin.to_owned() })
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
