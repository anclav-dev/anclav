//! Subprocess pipe capture, timeout polling, process-group termination, and
//! neutral read-only toolchain symlink staging helpers.

use std::fs;
use std::io::Read;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};
use std::thread;
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process_group};

use crate::error::HostBuildError;
use crate::snapshot_copy::create_private_dir;

/// Poll interval while waiting for a sandboxed build child with a timeout.
const WAIT_POLL_INTERVAL: Duration = Duration::from_millis(10);
/// Chunk size used while draining child stdout/stderr pipes.
const READ_CHUNK_BYTES: usize = 8192;
/// Standard exit code reported when a build exceeds its timeout.
const TIMEOUT_EXIT_CODE: i32 = 124;
/// Fallback exit code when a process terminates via signal without an exit code.
const SIGNAL_FALLBACK_EXIT_CODE: i32 = 137;
/// Narrow read-only subdirectories exposed from `cargo_home_readonly` (never the root,
/// so `.cargo/credentials*` stays denied).
pub(crate) const CARGO_READONLY_SUBDIRS: &[&str] = &["registry", "git", "bin"];

/// Captured process output and status from a bounded, process-group-guarded execution.
pub(crate) struct CapturedRun {
    pub(crate) exit_code: i32,
    pub(crate) timed_out: bool,
    pub(crate) duration_ms: u64,
    pub(crate) stdout: Vec<u8>,
    pub(crate) stdout_truncated: bool,
    pub(crate) stderr: Vec<u8>,
    pub(crate) stderr_truncated: bool,
}

/// Spawns `cmd`, captures bounded stdout/stderr, enforces `timeout`, and reaps the
/// child process group unconditionally on completion or early unwind.
pub(crate) fn run_captured_command(
    cmd: &mut Command,
    timeout: Duration,
    cap: usize,
) -> Result<CapturedRun, HostBuildError> {
    let started = Instant::now();
    let mut child = cmd
        .spawn()
        .map_err(|e| HostBuildError::io("spawn sandbox-exec build", e))?;
    let child_pid = child.id();
    let mut pg_guard = ProcessGroupGuard::new(child_pid);

    let stdout_handle = child
        .stdout
        .take()
        .map(|pipe| thread::spawn(move || read_bounded(pipe, cap)));
    let stderr_handle = child
        .stderr
        .take()
        .map(|pipe| thread::spawn(move || read_bounded(pipe, cap)));

    let (status, timed_out) = wait_with_timeout(&mut child, child_pid, timeout)?;
    // Always reap any backgrounded descendants holding stdout/stderr open
    // before joining the reader threads.
    kill_child_process_group(child_pid);
    pg_guard.disarm();
    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

    let (stdout, stdout_truncated) = join_reader(stdout_handle);
    let (stderr, stderr_truncated) = join_reader(stderr_handle);
    let exit_code = if timed_out {
        TIMEOUT_EXIT_CODE
    } else {
        status.and_then(|s| s.code()).unwrap_or(SIGNAL_FALLBACK_EXIT_CODE)
    };
    Ok(CapturedRun {
        exit_code,
        timed_out,
        duration_ms,
        stdout,
        stdout_truncated,
        stderr,
        stderr_truncated,
    })
}

/// RAII guard that kills a spawned child's process group if the runner returns early or panics.
pub(crate) struct ProcessGroupGuard(Option<u32>);

impl ProcessGroupGuard {
    pub(crate) fn new(pid: u32) -> Self {
        Self(Some(pid))
    }

    pub(crate) fn disarm(&mut self) {
        self.0 = None;
    }
}

impl Drop for ProcessGroupGuard {
    fn drop(&mut self) {
        if let Some(pid) = self.0 {
            kill_child_process_group(pid);
        }
    }
}

/// Neutral symlink aliases inside `work_root/toolchain` so sandboxed processes do not
/// receive raw `/Users/<real_username>` paths in `CARGO_HOME`, `RUSTUP_HOME`, or `PATH`.
#[derive(Debug, Default)]
pub(crate) struct ToolchainLinks {
    pub(crate) root: Option<PathBuf>,
    pub(crate) cargo_home: Option<PathBuf>,
    pub(crate) cargo_bin: Option<PathBuf>,
    pub(crate) real_cargo_bin: Option<PathBuf>,
    pub(crate) rustup_home: Option<PathBuf>,
}

impl ToolchainLinks {
    pub(crate) fn stage(
        work_root: &Path,
        cargo_home_readonly: Option<&Path>,
        rustup_home_readonly: Option<&Path>,
    ) -> Result<Self, HostBuildError> {
        if cargo_home_readonly.is_none() && rustup_home_readonly.is_none() {
            return Ok(Self::default());
        }
        let root = work_root.join("toolchain");
        create_private_dir(&root, "create neutral toolchain symlink directory")?;
        let mut links = Self {
            root: Some(root.clone()),
            ..Self::default()
        };

        if let Some(cargo_src) = cargo_home_readonly {
            let base = fs::canonicalize(cargo_src).unwrap_or_else(|_| cargo_src.to_path_buf());
            let cargo_dir = root.join("cargo");
            create_private_dir(&cargo_dir, "create neutral cargo-home directory")?;
            for sub in CARGO_READONLY_SUBDIRS {
                let target = base.join(sub);
                if target.exists() {
                    let canonical = fs::canonicalize(&target).unwrap_or(target);
                    let link_path = cargo_dir.join(sub);
                    symlink(&canonical, &link_path)
                        .map_err(|e| HostBuildError::io("create neutral cargo symlink", e))?;
                    if *sub == "bin" {
                        links.cargo_bin = Some(link_path);
                        links.real_cargo_bin = Some(canonical);
                    }
                }
            }
            links.cargo_home = Some(cargo_dir);
        }

        if let Some(rustup_src) = rustup_home_readonly {
            let canonical = fs::canonicalize(rustup_src).unwrap_or_else(|_| rustup_src.to_path_buf());
            let link_path = root.join("rustup");
            symlink(&canonical, &link_path)
                .map_err(|e| HostBuildError::io("create neutral rustup symlink", e))?;
            links.rustup_home = Some(link_path);
        }

        Ok(links)
    }

    /// Rewrites any `PATH` entry pointing at the host's real cargo bin directory to the neutral
    /// symlink (for Cargo builds) or removes it (for non-Cargo tools) so real host home paths
    /// never enter the sandboxed environment.
    pub(crate) fn scrub_path(&self, raw_path: &str, cargo_home_readonly: Option<&Path>) -> String {
        let real_bin = self.real_cargo_bin.clone().or_else(|| {
            cargo_home_readonly.map(|p| {
                let b = p.join("bin");
                fs::canonicalize(&b).unwrap_or(b)
            })
        });
        let Some(real_bin) = real_bin else {
            return raw_path.to_owned();
        };
        let neutral_str = self.cargo_bin.as_ref().map(|p| p.to_string_lossy());
        raw_path
            .split(':')
            .filter_map(|entry| {
                if !entry.is_empty() && fs::canonicalize(entry).is_ok_and(|canon| canon == real_bin) {
                    neutral_str.as_deref()
                } else {
                    Some(entry)
                }
            })
            .collect::<Vec<_>>()
            .join(":")
    }

    /// Maps a tool binary inside the real cargo bin directory to its neutral symlink equivalent.
    pub(crate) fn scrub_tool_bin(&self, tool_bin: &Path) -> PathBuf {
        if let (Some(real_bin), Some(neutral_bin)) = (&self.real_cargo_bin, &self.cargo_bin)
            && let Ok(canon) = fs::canonicalize(tool_bin)
            && let Ok(rel) = canon.strip_prefix(real_bin)
        {
            return neutral_bin.join(rel);
        }
        tool_bin.to_path_buf()
    }
}

pub(crate) fn read_bounded<R: Read>(mut reader: R, limit: usize) -> (Vec<u8>, bool) {
    let mut out = Vec::new();
    let mut truncated = false;
    let mut buf = [0u8; READ_CHUNK_BYTES];
    loop {
        match reader.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if out.len() < limit {
                    let take = (limit - out.len()).min(n);
                    out.extend_from_slice(&buf[..take]);
                    if take < n {
                        truncated = true;
                    }
                } else {
                    truncated = true;
                }
            }
        }
    }
    (out, truncated)
}

pub(crate) fn join_reader(handle: Option<thread::JoinHandle<(Vec<u8>, bool)>>) -> (Vec<u8>, bool) {
    match handle {
        Some(h) => h.join().unwrap_or_else(|_| (Vec::new(), true)),
        None => (Vec::new(), false),
    }
}

pub(crate) fn wait_with_timeout(
    child: &mut Child,
    child_pid: u32,
    timeout: Duration,
) -> Result<(Option<ExitStatus>, bool), HostBuildError> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|e| HostBuildError::io("poll sandboxed build child", e))?
        {
            return Ok((Some(status), false));
        }
        if Instant::now() >= deadline {
            kill_child_process_group(child_pid);
            let _ = child.kill();
            let status = child
                .wait()
                .map_err(|e| HostBuildError::io("reap timed-out build child", e))?;
            return Ok((Some(status), true));
        }
        thread::sleep(WAIT_POLL_INTERVAL);
    }
}

pub(crate) fn kill_child_process_group(pid: u32) {
    if let Ok(raw) = i32::try_from(pid)
        && let Some(pgid) = Pid::from_raw(raw)
    {
        let _ = kill_process_group(pgid, Signal::KILL);
    }
}
