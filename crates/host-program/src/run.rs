//! Bounded host-program execution with a wall-clock deadline, process-group
//! isolation, and capped concurrent stdout/stderr capture.
//!
//! Every child runs in its own Unix process group (`process_group(0)`). Pipe
//! drains finish BEFORE the leader is reaped so the un-reaped zombie pins the
//! leader's PID/PGID in the kernel; any timeout or error therefore kills the
//! entire process group (`SIGKILL`) with zero PID/PGID reuse hazard and reaps
//! cleanly with zero zombies.

use std::fmt;
use std::io::{self, Read};
use std::os::unix::process::CommandExt as _;
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process_group as sys_kill_pg};
use zeroize::Zeroizing;

/// Initial wait between `try_wait` checks; doubles up to [`POLL_MAX`].
const POLL_FIRST: Duration = Duration::from_millis(2);
const POLL_MAX: Duration = Duration::from_millis(25);
const DRAIN_CHUNK_BYTES: usize = 4096;

/// Limits for running a short-lived host command to completion.
#[derive(Debug, Clone, Copy)]
pub struct RunLimits {
    /// Total wall-clock deadline from spawn to exit and pipe drain.
    pub timeout: Duration,
    /// Maximum stdout bytes retained (`0` redirects stdout to `/dev/null`).
    pub stdout_cap: usize,
    /// Maximum stderr bytes retained (`0` redirects stderr to `/dev/null`).
    pub stderr_cap: usize,
}

impl RunLimits {
    /// Convenience constructor with identical timeout and explicit stdout/stderr caps.
    pub const fn new(timeout: Duration, stdout_cap: usize, stderr_cap: usize) -> Self {
        Self {
            timeout,
            stdout_cap,
            stderr_cap,
        }
    }
}

/// Output of a completed bounded command run.
#[derive(Debug)]
pub struct RunOutput {
    pub status: ExitStatus,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub stdout_truncated: bool,
    pub stderr_truncated: bool,
}

/// Output of a completed bounded command run whose stdout and stderr may carry
/// secrets and are scrubbed on drop on every path (success, truncation, timeout,
/// reallocation, or error).
pub struct RunOutputZeroizing {
    pub status: ExitStatus,
    pub stdout: Zeroizing<Vec<u8>>,
    pub stderr: Zeroizing<Vec<u8>>,
    pub stdout_truncated: bool,
    pub stderr_truncated: bool,
}

impl fmt::Debug for RunOutputZeroizing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RunOutputZeroizing")
            .field("status", &self.status)
            .field("stdout_truncated", &self.stdout_truncated)
            .field("stderr_truncated", &self.stderr_truncated)
            .finish_non_exhaustive()
    }
}

/// Why a bounded command run failed before producing an exit status.
#[derive(Debug)]
pub enum RunError {
    Spawn(io::Error),
    Wait(io::Error),
    TimedOut,
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Spawn(err) => write!(f, "failed to start program: {err}"),
            Self::Wait(err) => write!(f, "failed while waiting for program: {err}"),
            Self::TimedOut => f.write_str("program timed out"),
        }
    }
}

impl std::error::Error for RunError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Spawn(err) | Self::Wait(err) => Some(err),
            Self::TimedOut => None,
        }
    }
}

/// Kills every process in the Unix process group led by `leader` with `SIGKILL`.
pub fn kill_process_group(leader: u32) {
    if let Some(pid) = i32::try_from(leader).ok().and_then(Pid::from_raw) {
        let _ = sys_kill_pg(pid, Signal::KILL);
    }
}

/// Owns a spawned process-group leader until it is reaped; on drop, kills the
/// entire process group (only while un-reaped so PID/PGID is still pinned) and
/// reaps the leader so no zombies or stray children survive.
struct GroupGuard {
    child: Child,
    leader: u32,
    reaped: bool,
}

impl GroupGuard {
    fn new(child: Child) -> Self {
        let leader = child.id();
        Self {
            child,
            leader,
            reaped: false,
        }
    }

    fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        let status = self.child.try_wait()?;
        if status.is_some() {
            self.reaped = true;
        }
        Ok(status)
    }

    fn kill_and_reap(&mut self) {
        if !self.reaped {
            kill_process_group(self.leader);
            let _ = self.child.kill();
            let _ = self.child.wait();
            self.reaped = true;
        }
    }
}

impl Drop for GroupGuard {
    fn drop(&mut self) {
        self.kill_and_reap();
    }
}

/// Runs `cmd` in its own process group with `stdin` closed, bounded stdout/stderr,
/// and a hard wall-clock deadline.
pub fn run_bounded(cmd: &mut Command, limits: RunLimits) -> Result<RunOutput, RunError> {
    let mut out = run_inner(cmd, limits, None)?;
    Ok(RunOutput {
        status: out.status,
        stdout: std::mem::take(&mut *out.stdout),
        stderr: std::mem::take(&mut *out.stderr),
        stdout_truncated: out.stdout_truncated,
        stderr_truncated: out.stderr_truncated,
    })
}

/// Runs `cmd` in its own process group, feeding `stdin` on a dedicated writer
/// thread via `feed_stdin`, with bounded stdout/stderr and a hard deadline.
pub fn run_bounded_with_stdin<F>(
    cmd: &mut Command,
    limits: RunLimits,
    feed_stdin: F,
) -> Result<RunOutput, RunError>
where
    F: FnOnce(ChildStdin) + Send + 'static,
{
    let mut out = run_inner(cmd, limits, Some(Box::new(feed_stdin)))?;
    Ok(RunOutput {
        status: out.status,
        stdout: std::mem::take(&mut *out.stdout),
        stderr: std::mem::take(&mut *out.stderr),
        stdout_truncated: out.stdout_truncated,
        stderr_truncated: out.stderr_truncated,
    })
}

/// Like [`run_bounded`], keeping stdout and stderr in [`Zeroizing`] buffers
/// that are scrubbed on drop on every path.
pub fn run_bounded_zeroizing(cmd: &mut Command, limits: RunLimits) -> Result<RunOutputZeroizing, RunError> {
    run_inner(cmd, limits, None)
}

/// Like [`run_bounded_with_stdin`], keeping stdout and stderr in [`Zeroizing`]
/// buffers that are scrubbed on drop on every path.
pub fn run_bounded_zeroizing_with_stdin<F>(
    cmd: &mut Command,
    limits: RunLimits,
    feed_stdin: F,
) -> Result<RunOutputZeroizing, RunError>
where
    F: FnOnce(ChildStdin) + Send + 'static,
{
    run_inner(cmd, limits, Some(Box::new(feed_stdin)))
}

type StdinFeeder = Box<dyn FnOnce(ChildStdin) + Send + 'static>;
type DrainPair = (Zeroizing<Vec<u8>>, bool);

fn run_inner(
    cmd: &mut Command,
    limits: RunLimits,
    feed_stdin: Option<StdinFeeder>,
) -> Result<RunOutputZeroizing, RunError> {
    cmd.stdin(if feed_stdin.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    })
    .stdout(if limits.stdout_cap > 0 {
        Stdio::piped()
    } else {
        Stdio::null()
    })
    .stderr(if limits.stderr_cap > 0 {
        Stdio::piped()
    } else {
        Stdio::null()
    })
    .process_group(0);

    let child = cmd.spawn().map_err(RunError::Spawn)?;
    let mut guard = GroupGuard::new(child);

    if let (Some(stdin), Some(feed)) = (guard.child.stdin.take(), feed_stdin) {
        thread::Builder::new()
            .name("host-prog-stdin".into())
            .spawn(move || feed(stdin))
            .map_err(RunError::Spawn)?;
    }

    let out_rx = guard
        .child
        .stdout
        .take()
        .map(|pipe| spawn_capped_drain("host-prog-out", pipe, limits.stdout_cap))
        .transpose()?;
    let err_rx = guard
        .child
        .stderr
        .take()
        .map(|pipe| spawn_capped_drain("host-prog-err", pipe, limits.stderr_cap))
        .transpose()?;

    let deadline = Instant::now() + limits.timeout;

    // Wait for pipe drains BEFORE reaping the leader: even if the leader has
    // already exited as a zombie, leaving it un-reaped pins its PID/PGID in the
    // kernel so killing the process group on timeout can never hit a reused PID.
    let (stdout, stdout_truncated) = recv_or_kill(out_rx, deadline, &mut guard)?;
    let (stderr, stderr_truncated) = recv_or_kill(err_rx, deadline, &mut guard)?;

    let mut poll = POLL_FIRST;
    let status = loop {
        match guard.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    guard.kill_and_reap();
                    return Err(RunError::TimedOut);
                }
                thread::sleep(poll.min(remaining));
                poll = (poll * 2).min(POLL_MAX);
            }
            Err(err) => {
                guard.kill_and_reap();
                return Err(RunError::Wait(err));
            }
        }
    };

    Ok(RunOutputZeroizing {
        status,
        stdout,
        stderr,
        stdout_truncated,
        stderr_truncated,
    })
}

fn extend_zeroizing(buf: &mut Zeroizing<Vec<u8>>, src: &[u8]) {
    if buf.len() + src.len() > buf.capacity() {
        let next_cap = (buf.len() + src.len())
            .max(buf.capacity().saturating_mul(2))
            .max(256);
        let mut grown = Zeroizing::new(Vec::with_capacity(next_cap));
        grown.extend_from_slice(buf);
        grown.extend_from_slice(src);
        *buf = grown;
    } else {
        buf.extend_from_slice(src);
    }
}

fn spawn_capped_drain(
    name: &'static str,
    mut pipe: impl Read + Send + 'static,
    cap: usize,
) -> Result<mpsc::Receiver<DrainPair>, RunError> {
    let (tx, rx) = mpsc::channel();
    thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            let mut buf = Zeroizing::new(Vec::new());
            let mut chunk = Zeroizing::new([0u8; DRAIN_CHUNK_BYTES]);
            let mut truncated = false;
            loop {
                match pipe.read(&mut *chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        let room = cap.saturating_sub(buf.len());
                        if room > 0 {
                            let take = n.min(room);
                            extend_zeroizing(&mut buf, &chunk[..take]);
                            if n > take {
                                truncated = true;
                            }
                        } else {
                            truncated = true;
                        }
                    }
                    Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
            let _ = tx.send((buf, truncated));
        })
        .map_err(RunError::Spawn)?;
    Ok(rx)
}

fn recv_or_kill(
    rx: Option<mpsc::Receiver<DrainPair>>,
    deadline: Instant,
    guard: &mut GroupGuard,
) -> Result<DrainPair, RunError> {
    let Some(rx) = rx else {
        return Ok((Zeroizing::new(Vec::new()), false));
    };
    let left = deadline.saturating_duration_since(Instant::now());
    match rx.recv_timeout(left) {
        Ok(pair) => Ok(pair),
        Err(mpsc::RecvTimeoutError::Timeout) => {
            guard.kill_and_reap();
            Err(RunError::TimedOut)
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => Ok((Zeroizing::new(Vec::new()), false)),
    }
}

#[cfg(test)]
#[path = "run_tests.rs"]
mod tests;
