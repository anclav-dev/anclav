//! Bounded synchronous subprocess execution with optional `stdin` streaming
//! and timeout enforcement for `wsl.exe` lifecycle commands.

use std::io::{self, Read, Write};
use std::process::Stdio;
use std::time::{Duration, Instant};

use super::CommandOutput;
use crate::wsl::{SYNC_TEMP_PREFIX, WslCommandSpec};

pub(crate) const DEFAULT_WSL_TIMEOUT: Duration = Duration::from_secs(15);
pub(crate) const PROBE_WSL_TIMEOUT: Duration = Duration::from_secs(30);
pub(crate) const SYNC_WSL_TIMEOUT: Duration = Duration::from_secs(120);
pub(crate) const IMPORT_WSL_TIMEOUT: Duration = Duration::from_secs(300);
const POLL_INTERVAL: Duration = Duration::from_millis(25);

/// Returns the bounded execution timeout for a `wsl.exe` command (`300s` for
/// `--import`, `120s` for in-place binary sync, `30s` for distro `-d` cold-boot
/// probes/stamps, `15s` for fast `--status`/`--version`/`--list` queries) so a
/// hung `wslservice` cannot wedge `bootstrap_lock` indefinitely.
pub(crate) fn command_timeout(spec: &WslCommandSpec) -> Duration {
    match spec.args.first().and_then(|a| a.to_str()) {
        Some("--import") => IMPORT_WSL_TIMEOUT,
        Some("-d") => {
            if spec.stdin.as_deref().is_some_and(|b| {
                b.windows(SYNC_TEMP_PREFIX.len())
                    .any(|w| w == SYNC_TEMP_PREFIX.as_bytes())
            }) {
                SYNC_WSL_TIMEOUT
            } else {
                PROBE_WSL_TIMEOUT
            }
        }
        _ => DEFAULT_WSL_TIMEOUT,
    }
}

/// Spawns `cmd` with optional `stdin` payload and piped stdout/stderr, drives all
/// pipes concurrently on helper threads to avoid buffer deadlocks, and kills the
/// child on timeout.
pub(crate) fn run_command_with_timeout(
    cmd: &mut std::process::Command,
    stdin_data: Option<&[u8]>,
    timeout: Duration,
) -> io::Result<CommandOutput> {
    cmd.stdin(if stdin_data.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    })
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    let mut child = cmd.spawn()?;
    let in_thread = stdin_data.map(|bytes| {
        let payload = bytes.to_vec();
        let stdin_pipe = child.stdin.take();
        std::thread::spawn(move || {
            if let Some(mut w) = stdin_pipe {
                let _ = w.write_all(&payload);
            }
        })
    });
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();

    let out_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut r) = stdout_pipe {
            let _ = r.read_to_end(&mut buf);
        }
        buf
    });
    let err_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut r) = stderr_pipe {
            let _ = r.read_to_end(&mut buf);
        }
        buf
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => std::thread::sleep(POLL_INTERVAL),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e);
            }
        }
    };

    let Some(s) = status else {
        // Detach pipe threads on timeout: if a grandchild process inherited
        // pipes, joining here would block indefinitely.
        drop(in_thread);
        drop(out_thread);
        drop(err_thread);
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            format!("wsl command timed out after {}s", timeout.as_secs()),
        ));
    };

    if let Some(t) = in_thread {
        let _ = t.join();
    }
    let stdout = out_thread.join().unwrap_or_default();
    let stderr = err_thread.join().unwrap_or_default();
    Ok(CommandOutput {
        success: s.success(),
        stdout,
        stderr,
    })
}
