//! Host-side `vsock:7003` listener for the opt-in host build bridge (ADR 0030).
//!
//! Only bound when `VmSpec::host_build` is explicitly present and enabled.
//! Answers the machine's «do you have this one?» ([`ToolGate`]), runs the
//! computer's developer tools one at a time per VM (the others wait), live project
//! allowlisting, read-only trust baseline lookups, the configured runner
//! (`LocalSandboxedMac` or `LocalFullMac`), records each build's end for the
//! settings, and sends sanitized error responses that never leak host paths or
//! usernames to the guest.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use anclav_domain::{HostBuildMode, IdleReason};
use anclav_guest_protocol::host_build::{
    HostBuildArrival, HostBuildFrameError, HostBuildRun, HostBuildWireRequest, HostBuildWireResponse,
    MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES, OLDER_IMAGE_REASON, OlderBuildRequest, read_frame, write_frame,
};
use anclav_host_build::{
    BuildRequest, BuildRunner, DeveloperTools, LocalFullMac, LocalFullMacConfig, LocalSandboxedMac,
    LocalSandboxedMacConfig,
};
use anclav_vmm_protocol::HostBuildSpec;
use anclav_vmm_protocol::host_build::HostBuildResult;
use anyhow::{Context, Result};

use crate::host_build_gate::ToolGate;
use crate::host_build_io::{
    DeadlineReader, PRIVATE_FILE_MODE, STOPPED, Turn, fit_response_to_frame, load_approved_baseline,
    lookup_project, map_error_to_response, record, write_record,
};
use crate::idle::Idle;
use crate::projects::Projects;

pub use crate::host_build_io::{Live, replace_projects, set_mode};

/// Optional hook invoked before a host build to flush pending guest-to-host project sync.
pub type SyncFlusher = Arc<dyn Fn(&str, Duration) + Send + Sync>;

/// Maximum simultaneous socket connections accepted while one build runs.
const MAX_CONCURRENT_CONNS: usize = 8;
/// Total deadline allowed for a guest to transmit one complete build request frame.
const REQUEST_READ_TIMEOUT: Duration = Duration::from_secs(10);
/// Maximum time allowed for writing a build response frame back to the guest.
const RESPONSE_WRITE_TIMEOUT: Duration = Duration::from_secs(30);
/// Short write timeout used on the accept thread when refusing overflow connections.
const OVERFLOW_WRITE_TIMEOUT: Duration = Duration::from_millis(500);
/// Bounded wait to flush pending guest edits into the host project tree before snapshotting.
const SYNC_FLUSH_TIMEOUT: Duration = Duration::from_secs(5);
/// Per-stream output byte cap so combined stdout + stderr JSON fits inside `MAX_RESPONSE_BYTES`.
const PER_STREAM_OUTPUT_CAP: usize = 512 * 1024;
/// The refusal for a program that is not among this computer's developer tools.
const NOT_A_DEVELOPER_TOOL: &str = "not a developer tool on this computer";

/// Everything one machine's bridge serves with.
pub struct Bridge {
    spec: HostBuildSpec,
    live: Live,
    runner: Arc<dyn BuildRunner>,
    gate: ToolGate,
    sync_flush: Option<SyncFlusher>,
    idle: Option<Arc<Idle>>,
    /// Where the last build's record goes (the machine's run directory).
    run_dir: Option<PathBuf>,
    /// One run at a time; the others wait their turn.
    turn: Turn,
}

impl Bridge {
    /// A bridge for `spec` over `live` with `runner`; no sync flush, idle hold or
    /// record until set.
    pub fn new(spec: HostBuildSpec, live: Live, runner: Arc<dyn BuildRunner>) -> Self {
        let gate = ToolGate::new(developer_tools(&spec));
        Self {
            spec,
            live,
            runner,
            gate,
            sync_flush: None,
            idle: None,
            run_dir: None,
            turn: Turn::default(),
        }
    }

    #[must_use]
    pub fn flushing_with(mut self, flush: SyncFlusher) -> Self {
        self.sync_flush = Some(flush);
        self
    }

    #[must_use]
    pub fn holding(mut self, idle: Arc<Idle>) -> Self {
        self.idle = Some(idle);
        self
    }

    #[must_use]
    pub fn recording_in(mut self, run_dir: &Path) -> Self {
        self.run_dir = Some(run_dir.to_path_buf());
        self
    }
}

/// The developer tools `spec` lets the machine run ([`DeveloperTools`]).
pub fn developer_tools(spec: &HostBuildSpec) -> DeveloperTools {
    spec.tool_dirs.iter().fold(
        DeveloperTools::new(spec.developer_dir.as_deref(), spec.cargo_home_readonly.as_deref()),
        |tools, dir| tools.with_dir(dir),
    )
}

/// Removes any stale socket at `path`, binds a fresh Unix listener, and restricts it to `0o600`.
pub fn bind_socket(path: &Path) -> Result<UnixListener> {
    let _ = fs::remove_file(path);
    let listener = UnixListener::bind(path).with_context(|| format!("bind {}", path.display()))?;
    fs::set_permissions(path, fs::Permissions::from_mode(PRIVATE_FILE_MODE))
        .with_context(|| format!("chmod 0600 {}", path.display()))?;
    Ok(listener)
}

/// Builds the configured macOS host runner (`LocalSandboxedMac` for `Restricted`,
/// `LocalFullMac` for `Full`) from `spec`.
pub fn make_runner(spec: &HostBuildSpec) -> Arc<dyn BuildRunner> {
    match spec.effective_mode() {
        HostBuildMode::Full => {
            let mut cfg = LocalFullMacConfig::new(
                spec.host_home.clone(),
                spec.host_username.clone(),
                spec.host_hostname.clone(),
            );
            cfg.developer_dir.clone_from(&spec.developer_dir);
            cfg.cargo_home.clone_from(&spec.cargo_home_readonly);
            cfg.tool_dirs.clone_from(&spec.tool_dirs);
            if let Some(ref path) = spec.tool_search_path {
                cfg.tool_search_path.clone_from(path);
            }
            Arc::new(LocalFullMac::new(cfg))
        }
        HostBuildMode::Restricted | HostBuildMode::Off => {
            let mut cfg = LocalSandboxedMacConfig::new(
                spec.scratch_root.clone(),
                spec.host_home.clone(),
                spec.host_username.clone(),
                spec.host_hostname.clone(),
            );
            cfg.anclav_home = Some(spec.anclav_home.clone());
            cfg.extra_readonly_roots.clone_from(&spec.extra_readonly_roots);
            cfg.developer_dir.clone_from(&spec.developer_dir);
            cfg.cargo_home_readonly.clone_from(&spec.cargo_home_readonly);
            cfg.rustup_home_readonly.clone_from(&spec.rustup_home_readonly);
            cfg.tool_dirs.clone_from(&spec.tool_dirs);
            if let Some(ref path) = spec.tool_search_path {
                cfg.tool_search_path.clone_from(path);
            }
            Arc::new(LocalSandboxedMac::new(cfg))
        }
    }
}

/// Serves incoming `vsock:7003` requests of the machine whose run directory is
/// `run_dir`, with the runner matching `spec.effective_mode()`.
pub fn serve(
    listener: &UnixListener,
    spec: HostBuildSpec,
    live: &Live,
    sync_projects: Arc<Projects>,
    idle: &Arc<Idle>,
    run_dir: &Path,
) {
    let runner = make_runner(&spec);
    let flusher: SyncFlusher = Arc::new(move |project, timeout| {
        let _ = sync_projects.flush(project, timeout);
    });
    let bridge = Bridge::new(spec, live.clone(), runner)
        .flushing_with(flusher)
        .holding(Arc::clone(idle))
        .recording_in(run_dir);
    serve_bridge(listener, &Arc::new(bridge));
}

/// Serves incoming requests over `listener` with `bridge`.
pub fn serve_bridge(listener: &UnixListener, bridge: &Arc<Bridge>) {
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
                handle_connection(conn, &bridge);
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

fn refused(reason: &str) -> HostBuildWireResponse {
    HostBuildWireResponse::Refused {
        reason: reason.to_owned(),
    }
}

fn handle_connection(mut stream: UnixStream, bridge: &Bridge) {
    let _ = stream.set_write_timeout(Some(RESPONSE_WRITE_TIMEOUT));

    let req: HostBuildArrival = {
        let mut reader = DeadlineReader::new(&mut stream, REQUEST_READ_TIMEOUT);
        match read_frame(&mut reader, MAX_REQUEST_BYTES) {
            Ok(req) => req,
            Err(e) => {
                // The error may quote what the machine sent: only its kind is logged.
                crate::diag::diag!("host-build request decode failed: {}", frame_error_kind(&e));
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
        HostBuildArrival::Current(HostBuildWireRequest::Lookup { name }) => HostBuildWireResponse::Lookup {
            found: bridge.spec.effective_mode().is_enabled()
                && !bridge.live.is_stopped()
                && bridge.gate.ask(&name).found(),
        },
        HostBuildArrival::Current(HostBuildWireRequest::Run(run)) => run_one(bridge, &run),
        HostBuildArrival::Older(older) => older_image(bridge, &older),
    };
    if let Err(e) = write_frame(&mut stream, &response, MAX_RESPONSE_BYTES) {
        crate::diag::diag!("host-build response write failed: {e}");
    }
}

/// A build asked by an older guest agent: never run (its request has none of
/// today's rules), the machine told to update its image, and the settings too.
fn older_image(bridge: &Bridge, older: &OlderBuildRequest) -> HostBuildWireResponse {
    crate::diag::diag!("host-build request from an older guest agent: its image needs updating");
    if let Some(ref run_dir) = bridge.run_dir
        && lookup_project(&bridge.live.projects, &older.project).is_some()
    {
        write_record(run_dir, &older.project, HostBuildResult::OlderImage);
    }
    refused(OLDER_IMAGE_REASON)
}

/// One build at a time per machine, the others waiting their turn; its end
/// recorded for the settings.
fn run_one(bridge: &Bridge, run: &HostBuildRun) -> HostBuildWireResponse {
    let Some(_turn) = bridge.turn.take(&bridge.live) else {
        return refused(if bridge.live.is_stopped() {
            STOPPED
        } else {
            "the build before it did not end in time"
        });
    };
    let _idle_guard = bridge.idle.as_ref().map(|i| i.hold_work(IdleReason::HostBuild));

    let response = fit_response_to_frame(execute_request(run, bridge));
    if let Some(ref run_dir) = bridge.run_dir
        && lookup_project(&bridge.live.projects, &run.project).is_some()
    {
        record(run_dir, &run.project, &response);
    }
    response
}

fn execute_request(req: &HostBuildRun, bridge: &Bridge) -> HostBuildWireResponse {
    let spec = &bridge.spec;
    let mode = spec.effective_mode();
    if mode.is_off() {
        return refused("host build bridge is disabled");
    }
    if bridge.live.is_stopped() {
        return refused(STOPPED);
    }

    let Some(project_dir) = lookup_project(&bridge.live.projects, &req.project) else {
        return refused("unknown project");
    };

    // The same question as a lookup, under the same limits: a run reveals no more.
    if !bridge.gate.ask(&req.program).found() {
        return refused(NOT_A_DEVELOPER_TOOL);
    }

    if let Some(ref flush) = bridge.sync_flush {
        flush(&req.project, SYNC_FLUSH_TIMEOUT);
    }

    let approved_baseline = if mode == HostBuildMode::Full {
        None
    } else {
        match load_approved_baseline(&spec.trust_store_path, &spec.profile_id, &req.project) {
            Ok(baseline) => baseline,
            Err(e) => {
                crate::diag::diag!("host-build trust store read failed: {e}");
                return refused("host build trust store is unreadable");
            }
        }
    };

    let mut build_req = BuildRequest::new(
        req.project.clone(),
        project_dir,
        req.program.clone(),
        req.args.clone(),
    );
    build_req.cwd_rel = req.cwd_rel.as_deref().map(PathBuf::from);
    build_req.max_output_bytes = PER_STREAM_OUTPUT_CAP;
    build_req.approved_baseline = approved_baseline;
    build_req.stop = Some(bridge.live.stop_flag());

    let result = bridge.runner.run(&build_req);
    if result.is_ok() {
        // Only what this computer has and ran: a developer tool's name, never its arguments.
        crate::diag::diag!("host-build: ran {} ({})", req.program, mode_word(mode));
    }
    match result {
        Ok(outcome) => HostBuildWireResponse::Completed {
            exit_code: outcome.exit_code,
            timed_out: outcome.timed_out,
            stdout: outcome.redacted_stdout,
            stderr: outcome.redacted_stderr,
            duration_ms: outcome.duration_ms,
        },
        Err(err) => map_error_to_response(&err),
    }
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

fn mode_word(mode: HostBuildMode) -> &'static str {
    if mode == HostBuildMode::Full {
        "full"
    } else {
        "sandboxed"
    }
}

#[cfg(test)]
#[path = "host_build_fixtures.rs"]
mod fixtures;

#[cfg(test)]
#[path = "host_build_tests.rs"]
mod tests;
