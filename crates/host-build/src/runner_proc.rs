//! Subprocess pipe capture, timeout polling, process-group termination, and
//! neutral read-only toolchain symlink staging helpers.

use std::fs::{self, DirBuilder, OpenOptions};
use std::io::Write as _;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process_group};

use crate::error::HostBuildError;
use crate::port::MAX_TIMEOUT;
use crate::runner_drain::{Drain, kill_holders};
use crate::runner_tree::{Descendants, process_start_time};
use crate::snapshot_copy::create_private_dir;

/// Poll interval while waiting for a sandboxed build child with a timeout.
const WAIT_POLL_INTERVAL: Duration = Duration::from_millis(10);
/// How long the output may still come once the run and what it started have ended,
/// before whoever holds the pipes is killed and they are closed.
const OUTPUT_GRACE: Duration = Duration::from_secs(2);
/// After the pipes' holders are killed, how long their last output may take.
const HOLDERS_GRACE: Duration = Duration::from_millis(500);
/// Standard exit code reported when a build exceeds its timeout.
pub(crate) const TIMEOUT_EXIT_CODE: i32 = 124;
/// Fallback exit code when a process terminates via signal without an exit code.
const SIGNAL_FALLBACK_EXIT_CODE: i32 = 137;
/// How often a running build's descendants are looked up ([`Descendants`]).
const OBSERVE_EVERY: Duration = Duration::from_secs(1);

/// Captured process output and status from a bounded, process-group-guarded execution.
pub(crate) struct CapturedRun {
    pub(crate) exit_code: i32,
    pub(crate) end: End,
    pub(crate) duration_ms: u64,
    pub(crate) stdout: Vec<u8>,
    pub(crate) stdout_truncated: bool,
    pub(crate) stderr: Vec<u8>,
    pub(crate) stderr_truncated: bool,
}

impl CapturedRun {
    pub(crate) fn timed_out(&self) -> bool {
        self.end == End::TimedOut
    }

    /// The run's outcome, or [`HostBuildError::Stopped`] when it was stopped.
    pub(crate) fn unless_stopped(self) -> Result<Self, HostBuildError> {
        if self.end == End::Stopped {
            Err(HostBuildError::Stopped)
        } else {
            Ok(self)
        }
    }
}

/// Grace added to `timeout` when recording a run's upper end bound for crash sweep.
const RUN_END_GRACE_SECS: u64 = 60;

/// How long a run may take, and the flag that ends it at once when set.
pub(crate) struct Limits<'a> {
    pub(crate) timeout: Duration,
    pub(crate) stop: Option<&'a AtomicBool>,
    /// Directory where active runs record `<pid>.pgid` while live (removed on completion).
    pub(crate) note_group: Option<&'a Path>,
}

/// Spawns `cmd` (in a process group of its own), captures bounded stdout/stderr,
/// enforces `limits`, and kills the group and every descendant still running
/// ([`Descendants`]) on completion, timeout, stop or early unwind. The output is
/// read without blocking ([`Drain`]): once the run has ended it gets
/// [`OUTPUT_GRACE`], then whoever still holds the pipes is killed and they are
/// closed, so nothing the run left behind can keep this call from returning.
pub(crate) fn run_captured_command(
    cmd: &mut Command,
    limits: &Limits<'_>,
    cap: usize,
) -> Result<CapturedRun, HostBuildError> {
    let started = Instant::now();
    let mut child = cmd
        .spawn()
        .map_err(|e| HostBuildError::io("spawn host build program", e))?;
    let child_pid = child.id();
    let _run_guard = limits
        .note_group
        .map(|dir| ActiveRunGuard::record(dir, child_pid, limits.timeout));
    let mut pg_guard = ProcessGroupGuard::new(child_pid);
    let mut drain = Drain::new(child.stdout.take(), child.stderr.take(), cap);

    let mut descendants = Descendants::of(child_pid);
    let (status, end) = wait_within(&mut child, &mut descendants, &mut drain, limits)?;
    // End any backgrounded descendants holding stdout/stderr open, then take
    // what output is left within a deadline of its own.
    descendants.kill_all();
    pg_guard.disarm();
    drain_within(&mut drain, OUTPUT_GRACE);
    if drain.open() {
        kill_holders(&drain, started.elapsed());
        drain_within(&mut drain, HOLDERS_GRACE);
    }
    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let [(stdout, stdout_truncated), (stderr, stderr_truncated)] = drain.finish();
    let exit_code = if end == End::TimedOut {
        TIMEOUT_EXIT_CODE
    } else {
        status.and_then(|s| s.code()).unwrap_or(SIGNAL_FALLBACK_EXIT_CODE)
    };
    Ok(CapturedRun {
        exit_code,
        end,
        duration_ms,
        stdout,
        stdout_truncated,
        stderr,
        stderr_truncated,
    })
}

/// RAII guard for `<place>/runs/<pid>.pgid`: stays on disk only while the run
/// is active (so a crash mid-run leaves it for `sweep_stale_places`), and is
/// removed automatically once the run and its descendants have finished.
struct ActiveRunGuard(Option<PathBuf>);

impl ActiveRunGuard {
    fn record(dir: &Path, child_pid: u32, timeout: Duration) -> Self {
        let Some(started) = process_start_time(child_pid) else {
            return Self(None);
        };
        if DirBuilder::new().recursive(true).mode(0o700).create(dir).is_err() {
            return Self(None);
        }
        let window = timeout
            .min(MAX_TIMEOUT)
            .as_secs()
            .saturating_add(RUN_END_GRACE_SECS);
        let max_end = started.add_secs(window);
        let path = dir.join(format!("{child_pid}.pgid"));
        let line = format!(
            "{child_pid}\t{}\t{}\n",
            started.as_unix_secs(),
            max_end.as_unix_secs()
        );
        let ok = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&path)
            .and_then(|mut f| f.write_all(line.as_bytes()))
            .is_ok();
        Self(ok.then_some(path))
    }
}

impl Drop for ActiveRunGuard {
    fn drop(&mut self) {
        if let Some(ref path) = self.0 {
            let _ = fs::remove_file(path);
        }
    }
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
    /// The real files of the rustup proxies the build's cargo bin links to.
    pub(crate) proxies: Vec<PathBuf>,
    /// The person's installed toolchains, the only part of their rustup home read.
    pub(crate) toolchains: Option<PathBuf>,
}

impl ToolchainLinks {
    /// `cargo` names the person's cargo home, the build's own one (in its scratch
    /// home) and the snapshot's lock file; `rustup` the person's rustup home and
    /// the build's own ([`crate::cargo_home`]).
    pub(crate) fn stage(
        work_root: &Path,
        cargo: Option<(&Path, &Path, &crate::cargo_home::LockFile)>,
        rustup: Option<(&Path, &Path)>,
        seen: crate::cargo_home::Seen<'_>,
    ) -> Result<Self, HostBuildError> {
        if cargo.is_none() && rustup.is_none() {
            return Ok(Self::default());
        }
        let root = work_root.join("toolchain");
        create_private_dir(&root, "create neutral toolchain symlink directory")?;
        let mut links = Self {
            root: Some(root.clone()),
            ..Self::default()
        };

        if let Some((real, home, lock)) = cargo {
            let real = fs::canonicalize(real).unwrap_or_else(|_| real.to_path_buf());
            let staged = crate::cargo_home::stage(&real, home, lock, seen)?;
            links.real_cargo_bin =
                Some(fs::canonicalize(real.join("bin")).unwrap_or_else(|_| real.join("bin")));
            links.cargo_bin = Some(staged.bin);
            links.cargo_home = Some(staged.home);
            links.proxies = staged.proxies;
        }

        if let Some((real, home)) = rustup {
            links.toolchains = Some(crate::cargo_home::stage_rustup(real, home, seen)?);
            links.rustup_home = Some(home.to_path_buf());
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

    /// Maps a tool binary inside the real cargo bin directory to its neutral symlink
    /// equivalent, by its own name: rustup's proxies are often links to `rustup`,
    /// and a proxy acts by the name it is started as.
    pub(crate) fn scrub_tool_bin(&self, tool_bin: &Path) -> PathBuf {
        if let (Some(real_bin), Some(neutral_bin)) = (&self.real_cargo_bin, &self.cargo_bin)
            && let (Some(dir), Some(name)) = (tool_bin.parent(), tool_bin.file_name())
            && fs::canonicalize(dir).is_ok_and(|d| &d == real_bin)
        {
            return neutral_bin.join(name);
        }
        tool_bin.to_path_buf()
    }
}

/// Reads `drain` until its pipes close or `grace` has passed.
fn drain_within(drain: &mut Drain, grace: Duration) {
    let until = Instant::now() + grace;
    while drain.open() && Instant::now() < until {
        drain.pump(WAIT_POLL_INTERVAL);
    }
}

/// How a wait ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
    Exited,
    TimedOut,
    Stopped,
}

/// Waits for `child` within `limits`, following its descendants meanwhile; on
/// timeout or stop kills all of it and reaps the child.
fn wait_within(
    child: &mut Child,
    descendants: &mut Descendants,
    drain: &mut Drain,
    limits: &Limits<'_>,
) -> Result<(Option<ExitStatus>, End), HostBuildError> {
    let deadline = Instant::now() + limits.timeout;
    let mut next_look = Instant::now() + OBSERVE_EVERY;
    loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|e| HostBuildError::io("poll host build child", e))?
        {
            return Ok((Some(status), End::Exited));
        }
        let now = Instant::now();
        let end = if limits.stop.is_some_and(|stop| stop.load(Ordering::Acquire)) {
            Some(End::Stopped)
        } else {
            (now >= deadline).then_some(End::TimedOut)
        };
        if let Some(end) = end {
            descendants.kill_all();
            let _ = child.kill();
            let status = child
                .wait()
                .map_err(|e| HostBuildError::io("reap ended host build child", e))?;
            return Ok((Some(status), end));
        }
        if now >= next_look {
            descendants.observe();
            next_look = now + OBSERVE_EVERY;
        }
        drain.pump(WAIT_POLL_INTERVAL);
    }
}

pub(crate) fn kill_child_process_group(pid: u32) {
    if let Ok(raw) = i32::try_from(pid)
        && let Some(pgid) = Pid::from_raw(raw)
    {
        let _ = kill_process_group(pgid, Signal::KILL);
    }
}
