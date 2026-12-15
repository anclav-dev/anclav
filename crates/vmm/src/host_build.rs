//! Host-side `vsock:7003` listener for the opt-in sandboxed macOS build bridge (ADR 0030).
//!
//! Only bound when `VmSpec::host_build` is explicitly present and enabled.
//! Enforces max 1 concurrent build per VM, live project allowlisting, read-only
//! trust baseline lookups, `LocalSandboxedMac` offline execution, and sanitized
//! error responses that never leak host paths or usernames to the guest.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use anclav_domain::{HostBuildMode, IdleReason};
use anclav_guest_protocol::host_build::{
    HostBuildWireRequest, HostBuildWireResponse, MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES, read_frame,
    write_frame,
};
use anclav_host_build::{
    BuildRequest, BuildRunner, BuildTool, LocalFullMac, LocalFullMacConfig, LocalSandboxedMac,
    LocalSandboxedMacConfig,
};
use anclav_vmm_protocol::HostBuildSpec;
use anyhow::{Context, Result};

use crate::host_build_io::{
    DeadlineReader, PRIVATE_FILE_MODE, fit_response_to_frame, load_approved_baseline, lookup_project,
    map_error_to_response,
};
use crate::idle::Idle;
use crate::projects::Projects;

pub use crate::host_build_io::{ProjectAllowlist, new_project_allowlist, replace_projects};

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
            if let Some(ref path) = spec.tool_search_path {
                cfg.tool_search_path.clone_from(path);
            }
            Arc::new(LocalSandboxedMac::new(cfg))
        }
    }
}

/// Serves incoming `vsock:7003` build requests using the runner matching `spec.effective_mode()`.
pub fn serve(
    listener: &UnixListener,
    spec: HostBuildSpec,
    projects: &ProjectAllowlist,
    sync_projects: Arc<Projects>,
    idle: &Arc<Idle>,
) {
    let runner = make_runner(&spec);
    let spec = Arc::new(spec);
    let flusher: SyncFlusher = Arc::new(move |project, timeout| {
        let _ = sync_projects.flush(project, timeout);
    });
    serve_with_runner(listener, &spec, projects, &runner, Some(&flusher), Some(idle));
}

/// Serves incoming build requests over `listener` with a caller-supplied [`BuildRunner`].
pub fn serve_with_runner(
    listener: &UnixListener,
    spec: &Arc<HostBuildSpec>,
    projects: &ProjectAllowlist,
    runner: &Arc<dyn BuildRunner>,
    sync_flush: Option<&SyncFlusher>,
    idle: Option<&Arc<Idle>>,
) {
    let build_running = Arc::new(AtomicBool::new(false));
    let active_conns = Arc::new(AtomicUsize::new(0));

    for conn in listener.incoming().flatten() {
        let prev = active_conns.fetch_add(1, Ordering::AcqRel);
        if prev >= MAX_CONCURRENT_CONNS {
            active_conns.fetch_sub(1, Ordering::AcqRel);
            let mut stream = conn;
            let _ = stream.set_write_timeout(Some(OVERFLOW_WRITE_TIMEOUT));
            let _ = write_frame(
                &mut stream,
                &HostBuildWireResponse::Refused {
                    reason: "too many concurrent build bridge connections".to_owned(),
                },
                MAX_RESPONSE_BYTES,
            );
            continue;
        }

        let spec = Arc::clone(spec);
        let projects = Arc::clone(projects);
        let runner = Arc::clone(runner);
        let sync_flush = sync_flush.cloned();
        let build_running = Arc::clone(&build_running);
        let active_conns_clone = Arc::clone(&active_conns);
        let conn_idle = idle.cloned();

        let spawned = std::thread::Builder::new()
            .name("host-build-req".into())
            .spawn(move || {
                let _conn_guard = ConnGuard(active_conns_clone);
                handle_connection(
                    conn,
                    &spec,
                    &projects,
                    runner.as_ref(),
                    sync_flush.as_ref(),
                    &build_running,
                    conn_idle.as_ref(),
                );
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

struct BuildGuard<'a>(&'a AtomicBool);

impl Drop for BuildGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

fn handle_connection(
    mut stream: UnixStream,
    spec: &HostBuildSpec,
    projects: &ProjectAllowlist,
    runner: &dyn BuildRunner,
    sync_flush: Option<&SyncFlusher>,
    build_running: &AtomicBool,
    idle: Option<&Arc<Idle>>,
) {
    let _ = stream.set_write_timeout(Some(RESPONSE_WRITE_TIMEOUT));

    let req: HostBuildWireRequest = {
        let mut reader = DeadlineReader::new(&mut stream, REQUEST_READ_TIMEOUT);
        match read_frame(&mut reader, MAX_REQUEST_BYTES) {
            Ok(req) => req,
            Err(e) => {
                eprintln!("anclav-vmm: host-build request decode failed: {e}");
                let _ = write_frame(
                    &mut stream,
                    &HostBuildWireResponse::Refused {
                        reason: "malformed build request".to_owned(),
                    },
                    MAX_RESPONSE_BYTES,
                );
                return;
            }
        }
    };

    if build_running
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        let _ = write_frame(
            &mut stream,
            &HostBuildWireResponse::Refused {
                reason: "a build is already running".to_owned(),
            },
            MAX_RESPONSE_BYTES,
        );
        return;
    }
    let _build_guard = BuildGuard(build_running);
    let _idle_guard = idle.map(|i| i.hold_work(IdleReason::HostBuild));

    let response = execute_request(&req, spec, projects, runner, sync_flush);
    let fitted = fit_response_to_frame(response);
    if let Err(e) = write_frame(&mut stream, &fitted, MAX_RESPONSE_BYTES) {
        eprintln!("anclav-vmm: host-build response write failed: {e}");
    }
}

fn execute_request(
    req: &HostBuildWireRequest,
    spec: &HostBuildSpec,
    projects: &ProjectAllowlist,
    runner: &dyn BuildRunner,
    sync_flush: Option<&SyncFlusher>,
) -> HostBuildWireResponse {
    let mode = spec.effective_mode();
    if mode.is_off() {
        return HostBuildWireResponse::Refused {
            reason: "host build bridge is disabled".to_owned(),
        };
    }

    let Some(project_dir) = lookup_project(projects, &req.project) else {
        return HostBuildWireResponse::Refused {
            reason: "unknown project".to_owned(),
        };
    };

    let Ok(tool) = BuildTool::try_from(req.tool.as_str()) else {
        return HostBuildWireResponse::Refused {
            reason: "unsupported build tool".to_owned(),
        };
    };

    if let Some(flush) = sync_flush {
        flush(&req.project, SYNC_FLUSH_TIMEOUT);
    }

    let approved_baseline = if mode == HostBuildMode::Full {
        eprintln!(
            "anclav-vmm: host-build [full] project={} tool={}",
            req.project,
            tool.as_binary_name()
        );
        None
    } else {
        match load_approved_baseline(&spec.trust_store_path, &spec.profile_id, &req.project) {
            Ok(baseline) => baseline,
            Err(e) => {
                eprintln!("anclav-vmm: host-build trust store read failed: {e}");
                return HostBuildWireResponse::Refused {
                    reason: "host build trust store is unreadable".to_owned(),
                };
            }
        }
    };

    let mut build_req = BuildRequest::new(req.project.clone(), project_dir, tool, req.args.clone());
    build_req.cwd_rel = req.cwd_rel.as_deref().map(PathBuf::from);
    build_req.max_output_bytes = PER_STREAM_OUTPUT_CAP;
    build_req.approved_baseline = approved_baseline;

    match runner.run(&build_req) {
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

#[cfg(test)]
#[path = "host_build_tests.rs"]
mod tests;
