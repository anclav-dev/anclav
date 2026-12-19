//! Transport-agnostic computer-tools bridge (ADR 0038).
//!
//! Gates every tool invocation through the unified ADR 0038 permission model
//! (`decide` + `answered`), queues 2-minute interactive asks, runs enabled tools
//! one at a time per machine over a synced project copy via the OS cage runner
//! (`LocalSandboxedMac`, `LocalSandboxedLinux`, or `LocalFullMac`), buffers
//! completed runs in memory, and sends sanitized responses that never leak host
//! paths, host usernames, or unenabled tools.
//!
//! Shared by both local `anclav-vmm` (`vsock:7003`) and `anclav-remote`
//! (reverse-forwarded Unix socket from remote Linux servers).

mod asks;
mod exec;
mod io;
mod live;
mod runner;

use std::any::Any;
use std::fmt;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use anclav_domain::Isolation;
use anclav_guest_protocol::host_build::{
    HostBuildArrival, HostBuildFrameError, HostBuildRun, HostBuildWireRequest, HostBuildWireResponse,
    MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES, OLDER_IMAGE_REASON, OlderBuildRequest, read_frame, write_frame,
};
use anclav_host_build::BuildRunner;
use anclav_vmm_protocol::HostBuildSpec;
use anclav_vmm_protocol::host_build::HostBuildResult;
use anyhow::{Context, Result};

use crate::io::{
    DeadlineReader, PRIVATE_FILE_MODE, STOPPED, Turn, fit_response_to_frame, lookup_project, record,
    write_record,
};

pub use anclav_guest_protocol::host_build as wire;

pub use crate::asks::DEFAULT_ASK_TIMEOUT;
pub use crate::exec::{execute_request, request_enable};
pub use crate::live::{Live, ProjectAllowlist, replace_projects};
pub use crate::runner::{detect_isolation, make_runner};

/// Receives notifications when pending asks or completed tool runs change, plus
/// sanitized host-side diagnostics.
pub trait BridgeObserver: Send + Sync {
    fn on_asks_changed(&self);
    fn on_runs_changed(&self);
    fn on_log(&self, message: &str) {
        tracing::warn!(target: "anclav_host_bridge", "{message}");
    }
}

/// Default observer that ignores ask/run change signals and logs via `tracing`.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopObserver;

impl BridgeObserver for NoopObserver {
    fn on_asks_changed(&self) {}
    fn on_runs_changed(&self) {}
}

/// Optional hook invoked before a tool run to flush pending guest-to-host project sync.
pub type SyncFlush = Arc<dyn Fn(&str, Duration) -> bool + Send + Sync>;

/// Opaque RAII guard returned by [`IdleHold`] for the duration of one tool run.
pub type IdleGuard = Box<dyn Any + Send>;

/// Optional hook invoked around a tool run to hold the machine/host awake.
pub type IdleHold = Arc<dyn Fn() -> IdleGuard + Send + Sync>;

/// Maximum simultaneous socket connections accepted while one tool runs.
const MAX_CONCURRENT_CONNS: usize = 8;
/// Total deadline allowed for a guest to transmit one complete request frame.
const REQUEST_READ_TIMEOUT: Duration = Duration::from_secs(10);
/// Maximum time allowed for writing a response frame back to the guest.
const RESPONSE_WRITE_TIMEOUT: Duration = Duration::from_secs(30);
/// Short write timeout used on the accept thread when refusing overflow connections.
const OVERFLOW_WRITE_TIMEOUT: Duration = Duration::from_millis(500);
/// Bounded wait to flush pending guest edits into the host project tree before snapshotting.
pub(crate) const SYNC_FLUSH_TIMEOUT: Duration = Duration::from_secs(5);
/// Per-stream output byte cap so combined stdout + stderr JSON fits inside `MAX_RESPONSE_BYTES`.
pub(crate) const PER_STREAM_OUTPUT_CAP: usize = 512 * 1024;
/// Refusal for a program not enabled for this profile (never reveals host tools).
pub(crate) const TOOL_NOT_ENABLED: &str = "this tool is not enabled for this profile";

/// Everything one machine's computer-tools bridge serves with.
pub struct Bridge {
    pub(crate) spec: HostBuildSpec,
    pub(crate) live: Live,
    pub(crate) runner: Arc<dyn BuildRunner>,
    pub(crate) isolation: Isolation,
    pub(crate) ask_timeout: Duration,
    pub(crate) sync_flush: Option<SyncFlush>,
    pub(crate) idle_hold: Option<IdleHold>,
    /// Where the last build's record (`host-build-last.json`) goes.
    run_dir: Option<PathBuf>,
    /// One run at a time; concurrent callers wait their turn.
    turn: Turn,
}

impl fmt::Debug for Bridge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Bridge")
            .field("profile_id", &self.spec.profile_id)
            .field("mode", &self.spec.effective_mode())
            .field("isolation", &self.isolation)
            .field("ask_timeout", &self.ask_timeout)
            .field("has_sync_flush", &self.sync_flush.is_some())
            .field("has_idle_hold", &self.idle_hold.is_some())
            .field("run_dir", &self.run_dir)
            .finish_non_exhaustive()
    }
}

impl Bridge {
    /// Creates a bridge for `spec` over `live` with `runner`; no sync flush, idle hold,
    /// or last-build record until configured.
    pub fn new(spec: HostBuildSpec, live: Live, runner: Arc<dyn BuildRunner>) -> Self {
        let isolation = detect_isolation(spec.effective_mode());
        Self {
            spec,
            live,
            runner,
            isolation,
            ask_timeout: DEFAULT_ASK_TIMEOUT,
            sync_flush: None,
            idle_hold: None,
            run_dir: None,
            turn: Turn::default(),
        }
    }

    #[must_use]
    pub fn flushing_with(mut self, flush: SyncFlush) -> Self {
        self.sync_flush = Some(flush);
        self
    }

    #[must_use]
    pub fn holding(mut self, hold: IdleHold) -> Self {
        self.idle_hold = Some(hold);
        self
    }

    #[must_use]
    pub fn recording_in(mut self, run_dir: &Path) -> Self {
        self.run_dir = Some(run_dir.to_path_buf());
        self
    }

    #[must_use]
    pub fn with_isolation(mut self, isolation: Isolation) -> Self {
        self.isolation = isolation;
        self
    }

    #[must_use]
    pub fn with_ask_timeout(mut self, timeout: Duration) -> Self {
        self.ask_timeout = timeout;
        self
    }

    /// Accesses the shared live state for this bridge.
    pub fn live(&self) -> &Live {
        &self.live
    }
}

/// Removes any stale socket at `path`, binds a fresh Unix listener, and restricts it to `0o600`.
pub fn bind_socket(path: &Path) -> Result<UnixListener> {
    let _ = fs::remove_file(path);
    let listener = UnixListener::bind(path).with_context(|| format!("bind {}", path.display()))?;
    fs::set_permissions(path, fs::Permissions::from_mode(PRIVATE_FILE_MODE))
        .with_context(|| format!("chmod 0600 {}", path.display()))?;
    Ok(listener)
}

/// Binds a `0o600` Unix listener at `path` and spawns a background thread serving `bridge`.
pub fn spawn_unix_listener(
    path: impl AsRef<Path>,
    bridge: Arc<Bridge>,
) -> Result<std::thread::JoinHandle<()>> {
    let listener = bind_socket(path.as_ref())?;
    std::thread::Builder::new()
        .name("host-build".into())
        .spawn(move || serve_listener(&listener, &bridge))
        .context("spawn host-build listener thread")
}

/// Serves incoming framed requests over `listener` with `bridge`.
pub fn serve_listener(listener: &UnixListener, bridge: &Arc<Bridge>) {
    let active_conns = Arc::new(AtomicUsize::new(0));

    for conn in listener.incoming().flatten() {
        let prev = active_conns.fetch_add(1, Ordering::AcqRel);
        if prev >= MAX_CONCURRENT_CONNS {
            active_conns.fetch_sub(1, Ordering::AcqRel);
            let mut stream = conn;
            let _ = stream.set_write_timeout(Some(OVERFLOW_WRITE_TIMEOUT));
            let _ = write_frame(
                &mut stream,
                &refused("too many concurrent build bridge connections"),
                MAX_RESPONSE_BYTES,
            );
            continue;
        }

        let bridge = Arc::clone(bridge);
        let active_conns_clone = Arc::clone(&active_conns);
        let spawned = std::thread::Builder::new()
            .name("host-build-req".into())
            .spawn(move || {
                let _conn_guard = ConnGuard(active_conns_clone);
                serve_stream(conn, &bridge);
            });
        if spawned.is_err() {
            active_conns.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

struct ConnGuard(Arc<AtomicUsize>);

impl Drop for ConnGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

pub(crate) fn refused(reason: &str) -> HostBuildWireResponse {
    HostBuildWireResponse::Refused {
        reason: reason.to_owned(),
    }
}

/// Handles one framed request/response exchange on an accepted Unix stream.
pub fn serve_stream(mut stream: UnixStream, bridge: &Bridge) {
    let _ = stream.set_write_timeout(Some(RESPONSE_WRITE_TIMEOUT));

    let req: HostBuildArrival = {
        let mut reader = DeadlineReader::new(&mut stream, REQUEST_READ_TIMEOUT);
        match read_frame(&mut reader, MAX_REQUEST_BYTES) {
            Ok(req) => req,
            Err(e) => {
                // The error may quote what the machine sent: only its kind is logged.
                bridge.live.log(&format!(
                    "host-build request decode failed: {}",
                    frame_error_kind(&e)
                ));
                let _ = write_frame(
                    &mut stream,
                    &refused("malformed build request"),
                    MAX_RESPONSE_BYTES,
                );
                return;
            }
        }
    };

    let response = match req {
        HostBuildArrival::Current(HostBuildWireRequest::Run(run)) => run_one(bridge, &run),
        HostBuildArrival::Current(HostBuildWireRequest::RequestEnable { name }) => {
            request_enable(bridge, &name)
        }
        HostBuildArrival::Older(older) => older_image(bridge, &older),
    };
    if let Err(e) = write_frame(&mut stream, &response, MAX_RESPONSE_BYTES) {
        bridge.live.log(&format!("host-build response write failed: {e}"));
    }
}

/// A build asked by an older guest agent: never run (its request has none of
/// today's rules), the machine told to update its image, and the settings too.
fn older_image(bridge: &Bridge, older: &OlderBuildRequest) -> HostBuildWireResponse {
    bridge
        .live
        .log("host-build request from an older guest agent: its image needs updating");
    if let Some(ref run_dir) = bridge.run_dir
        && lookup_project(&bridge.live.projects, &older.project).is_some()
    {
        write_record(run_dir, &older.project, HostBuildResult::OlderImage, &bridge.live);
    }
    refused(OLDER_IMAGE_REASON)
}

/// One run at a time per machine, the others waiting their turn; its end recorded.
fn run_one(bridge: &Bridge, run: &HostBuildRun) -> HostBuildWireResponse {
    let Some(_turn) = bridge.turn.take(&bridge.live) else {
        return refused(if bridge.live.is_stopped() {
            STOPPED
        } else {
            "the build before it did not end in time"
        });
    };
    let _idle_guard = bridge.idle_hold.as_ref().map(|hold| hold());

    let response = fit_response_to_frame(execute_request(run, bridge));
    if let Some(ref run_dir) = bridge.run_dir
        && lookup_project(&bridge.live.projects, &run.project).is_some()
    {
        record(run_dir, &run.project, &response, &bridge.live);
    }
    response
}

fn frame_error_kind(e: &HostBuildFrameError) -> &'static str {
    match e {
        HostBuildFrameError::Closed => "closed",
        HostBuildFrameError::EmptyFrame => "empty",
        HostBuildFrameError::TooLarge { .. } => "too large",
        HostBuildFrameError::Io(_) => "i/o error",
        HostBuildFrameError::Json(_) => "malformed",
    }
}

#[cfg(test)]
#[path = "fixtures.rs"]
mod fixtures;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
#[path = "asks_tests.rs"]
mod asks_tests;

#[cfg(test)]
#[path = "race_tests.rs"]
mod race_tests;
