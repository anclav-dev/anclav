//! Thin VMM adapter for the shared computer-tools bridge (`anclav-host-bridge`, ADR 0038).
//!
//! Wires `StatusBoard` (`BridgeObserver`), `Projects::flush` (`SyncFlush`), and
//! `Idle::hold_work(IdleReason::HostBuild)` (`IdleHold`) into `anclav_host_bridge::Bridge`.

use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anclav_domain::IdleReason;
use anclav_guest_protocol::{BootMode, HOST_BUILD_PORT};
use anclav_host_bridge::{Bridge, BridgeObserver, IdleHold, SyncFlush, make_runner, serve_listener};
use anclav_vmm_protocol::{HOST_BUILD_SOCKET, HostBuildSpec, VmSpec};
use anyhow::Result;

use crate::idle::Idle;
use crate::krun::Krun;
use crate::projects::Projects;
use crate::status::StatusBoard;

pub use anclav_host_bridge::{Live, bind_socket, replace_projects};

/// How `vsock:7003` is served: full local bridge or lightweight remote KVM relay.
pub enum HostBuildVsock {
    Local(UnixListener, Box<HostBuildSpec>, PathBuf),
    Relay(UnixListener, PathBuf),
}

pub fn bind_vsock(krun: &Krun, run_dir: &Path, spec: &VmSpec) -> Result<Option<HostBuildVsock>> {
    anclav_vmm_protocol::cleanup_host_build(run_dir);
    let local_hb = (spec.boot == BootMode::Run)
        .then(|| {
            spec.host_build
                .as_ref()
                .filter(|h| h.effective_mode().is_enabled())
        })
        .flatten();
    let relay_hb = spec.boot == BootMode::Run && local_hb.is_none() && spec.host_build_relay.is_some();
    if local_hb.is_none() && !relay_hb {
        return Ok(None);
    }
    let hb_path = run_dir.join(HOST_BUILD_SOCKET);
    let listener = bind_socket(&hb_path)?;
    krun.vsock_port(HOST_BUILD_PORT, &hb_path, false)?;
    Ok(Some(match local_hb {
        Some(hb) => HostBuildVsock::Local(listener, Box::new(hb.clone()), run_dir.to_path_buf()),
        None => HostBuildVsock::Relay(listener, run_dir.to_path_buf()),
    }))
}

/// Returns `(live, relay_gen)` for `control::Machine` matching `vsock`.
pub fn prepare(
    vsock: Option<&HostBuildVsock>,
    board: &Arc<StatusBoard>,
) -> (Option<Live>, Option<Arc<std::sync::atomic::AtomicU64>>) {
    match vsock {
        Some(HostBuildVsock::Local(_, spec, _)) => (Some(live_with_board(spec, Arc::clone(board))), None),
        Some(HostBuildVsock::Relay(..)) => (None, Some(Arc::new(std::sync::atomic::AtomicU64::new(0)))),
        None => (None, None),
    }
}

pub fn spawn_vsock(
    vsock: Option<HostBuildVsock>,
    live: Option<Live>,
    sync_projects: Arc<Projects>,
    idle: Arc<Idle>,
) -> Result<()> {
    match (vsock, live) {
        (Some(HostBuildVsock::Local(listener, spec, run_dir)), Some(live)) => {
            std::thread::Builder::new()
                .name("host-build".into())
                .spawn(move || serve(&listener, *spec, &live, sync_projects, &idle, &run_dir))?;
        }
        (Some(HostBuildVsock::Relay(listener, run_dir)), _) => {
            std::thread::Builder::new()
                .name("host-build-relay".into())
                .spawn(move || crate::host_build_relay::serve(&listener, &run_dir))?;
        }
        _ => {}
    }
    Ok(())
}

struct BoardObserver(Arc<StatusBoard>);

impl BridgeObserver for BoardObserver {
    fn on_asks_changed(&self) {
        self.0.bump_tool_asks();
    }

    fn on_runs_changed(&self) {
        self.0.bump_tool_runs();
    }

    fn on_log(&self, message: &str) {
        crate::diag::line(message);
    }
}

/// Live state wired to `board` so ask/run sequence counters mirror to `VmStatus`
/// and diagnostics land in `vmm.log`.
pub fn live_with_board(spec: &HostBuildSpec, board: Arc<StatusBoard>) -> Live {
    Live::with_observer(spec, Arc::new(BoardObserver(board)))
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
    let flusher: SyncFlush = Arc::new(move |project, timeout| sync_projects.flush(project, timeout));
    let idle = Arc::clone(idle);
    let hold: IdleHold = Arc::new(move || Box::new(idle.hold_work(IdleReason::HostBuild)));
    let bridge = Bridge::new(spec, live.clone(), runner)
        .flushing_with(flusher)
        .holding(hold)
        .recording_in(run_dir);
    serve_listener(listener, &Arc::new(bridge));
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests fail by panicking")]
mod tests {
    use super::*;

    #[test]
    fn board_observer_bumps_status_counters_and_logs_to_diag() {
        let dir = tempfile::tempdir().unwrap();
        let board = Arc::new(StatusBoard::new(dir.path().join("status.json")));
        let obs = BoardObserver(Arc::clone(&board));
        assert_eq!((board.get().tool_asks_seq, board.get().tool_runs_seq), (0, 0));
        obs.on_asks_changed();
        obs.on_runs_changed();
        obs.on_log("host-build adapter test");
        assert_eq!((board.get().tool_asks_seq, board.get().tool_runs_seq), (1, 1));
        assert!(
            crate::diag::written()
                .iter()
                .any(|l| l.contains("host-build adapter test"))
        );
    }
}
