//! Multi-process lease, observer forwarding, and stoppable Unix listener for
//! host-side Computer Tools bridges (`remote_bridge`, ADR 0038).

use std::collections::HashMap;
use std::fmt;
use std::io::ErrorKind;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use anclav_domain::{HostBuildMode, ProfileId, Server};
use anclav_host_bridge::{Bridge, BridgeObserver, Live, bind_socket, serve_stream};

use crate::held_files::{self, Held};
use crate::machines::{RemoteMachines, Result, short_dir_name};
use crate::remote_bridge::HostBuildPlanner;

const BRIDGE_RUN_FILE: &str = "host-build-run.json";
const BRIDGE_RUN_LOCK: &str = "host-build-run.lock";
const MAX_CONCURRENT_CONNS: usize = 8;

static BRIDGE_SEQ: AtomicU64 = AtomicU64::new(0);
pub(super) static BRIDGE_INSTANCE: AtomicU32 = AtomicU32::new(1);

/// Shared host-side bridge registry owned by [`RemoteMachines`].
#[derive(Default)]
pub(crate) struct RemoteBridges {
    pub(super) served: Mutex<HashMap<ProfileId, ServedBridge>>,
    pub(super) observer: Mutex<Option<Arc<dyn BridgeObserver>>>,
    pub(super) planner: Mutex<Option<HostBuildPlanner>>,
    pub(super) attach_gates: Mutex<HashMap<ProfileId, Arc<Mutex<()>>>>,
}

impl fmt::Debug for RemoteBridges {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let count = self.served.lock().unwrap_or_else(PoisonError::into_inner).len();
        f.debug_struct("RemoteBridges")
            .field("active", &count)
            .finish_non_exhaustive()
    }
}

pub(super) struct BridgeLease {
    pub(super) held: Held,
    pub(super) run: String,
}

pub(super) struct Counters {
    pub(super) asks: AtomicU32,
    pub(super) runs: AtomicU32,
}

pub(super) struct ForwardObserver {
    pub(super) bridges: Arc<RemoteBridges>,
    pub(super) counters: Arc<Counters>,
}

impl BridgeObserver for ForwardObserver {
    fn on_asks_changed(&self) {
        self.counters.asks.fetch_add(1, Ordering::AcqRel);
        let obs = self
            .bridges
            .observer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(obs) = obs {
            obs.on_asks_changed();
        }
    }

    fn on_runs_changed(&self) {
        self.counters.runs.fetch_add(1, Ordering::AcqRel);
        let obs = self
            .bridges
            .observer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(obs) = obs {
            obs.on_runs_changed();
        }
    }

    fn on_log(&self, message: &str) {
        let obs = self
            .bridges
            .observer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(obs) = obs {
            obs.on_log(message);
        }
    }
}

/// Active host-side bridge listener and multi-process lease for one server profile.
pub(crate) struct ServedBridge {
    pub(crate) live: Arc<Live>,
    pub(crate) local_sock: PathBuf,
    pub(crate) remote_run: String,
    pub(crate) server: Server,
    #[allow(dead_code, reason = "kept for mode inspection and diagnostics")]
    pub(crate) mode: HostBuildMode,
    pub(super) instance_id: u32,
    pub(super) counters: Arc<Counters>,
    pub(super) stop: Arc<AtomicBool>,
    pub(super) run: String,
    pub(super) _lease: Held,
}

impl ServedBridge {
    pub(super) fn stop(&self) {
        self.live.stop();
        if !self.stop.swap(true, Ordering::AcqRel) {
            let _ = UnixStream::connect(&self.local_sock);
            let _ = std::fs::remove_file(&self.local_sock);
        }
    }
}

impl Drop for ServedBridge {
    fn drop(&mut self) {
        self.stop();
    }
}

pub(super) fn next_bridge_socket(dir: &Path) -> PathBuf {
    let seq = BRIDGE_SEQ.fetch_add(1, Ordering::Relaxed);
    dir.join(format!("hb-{}-{seq}.sock", std::process::id()))
}

fn new_bridge_run() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let seq = BRIDGE_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{:x}-{nanos:x}-{seq:x}", std::process::id())
}

pub(super) fn spawn_stoppable_listener(
    local_sock: &Path,
    bridge: Arc<Bridge>,
    stop: Arc<AtomicBool>,
) -> Result<()> {
    let listener = bind_socket(local_sock).map_err(|e| format!("bind host-build bridge: {e}"))?;
    std::thread::Builder::new()
        .name("remote-host-build".into())
        .spawn(move || serve_stoppable(&listener, &bridge, &stop))
        .map_err(|e| format!("spawn host-build bridge listener: {e}"))?;
    Ok(())
}

fn serve_stoppable(listener: &UnixListener, bridge: &Arc<Bridge>, stop: &Arc<AtomicBool>) {
    let active = Arc::new(AtomicUsize::new(0));
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                if stop.load(Ordering::Acquire) {
                    break;
                }
                if active.fetch_add(1, Ordering::AcqRel) >= MAX_CONCURRENT_CONNS {
                    active.fetch_sub(1, Ordering::AcqRel);
                    let mut rejected = stream;
                    let _ = rejected.set_write_timeout(Some(std::time::Duration::from_secs(1)));
                    let _ = anclav_host_bridge::wire::write_frame(
                        &mut rejected,
                        &anclav_host_bridge::wire::HostBuildWireResponse::Refused {
                            reason: "too many concurrent computer-tool requests".into(),
                        },
                        anclav_host_bridge::wire::MAX_RESPONSE_BYTES,
                    );
                    continue;
                }
                let bridge = Arc::clone(bridge);
                let active_c = Arc::clone(&active);
                let spawned = std::thread::Builder::new()
                    .name("remote-hb-req".into())
                    .spawn(move || {
                        struct ConnGuard(Arc<AtomicUsize>);
                        impl Drop for ConnGuard {
                            fn drop(&mut self) {
                                self.0.fetch_sub(1, Ordering::AcqRel);
                            }
                        }
                        let _guard = ConnGuard(active_c);
                        serve_stream(stream, &bridge);
                    });
                if spawned.is_err() {
                    active.fetch_sub(1, Ordering::AcqRel);
                }
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
}

impl<P, S, K> RemoteMachines<P, S, K> {
    fn bridge_run_paths(&self, id: &ProfileId) -> (PathBuf, PathBuf) {
        let short = short_dir_name(id);
        (
            held_files::path(&self.state_root, &short, BRIDGE_RUN_LOCK),
            held_files::path(&self.state_root, &short, BRIDGE_RUN_FILE),
        )
    }

    pub(super) fn current_bridge_run(&self, id: &ProfileId) -> Result<Option<String>> {
        let (_, file) = self.bridge_run_paths(id);
        let run: String = held_files::read(&file)?;
        Ok((!run.is_empty()).then_some(run))
    }

    pub(super) fn bridge_run(&self, id: &ProfileId, fresh: bool) -> Result<String> {
        let (lock, file) = self.bridge_run_paths(id);
        Ok(held_files::update(&lock, &file, |run: &mut String| {
            let draw = fresh || run.is_empty();
            if draw {
                *run = new_bridge_run();
            }
            (run.clone(), draw)
        })?)
    }

    pub(super) fn bridge_lease(&self, id: &ProfileId, run: &str) -> Result<Option<BridgeLease>> {
        let what = format!("{run}.host-build.lock");
        let path = held_files::path(&self.state_root, &short_dir_name(id), &what);
        Ok(held_files::try_hold(&path)?.map(|held| BridgeLease {
            held,
            run: run.to_owned(),
        }))
    }

    pub(super) fn new_bridge_lease(&self, id: &ProfileId) -> Result<BridgeLease> {
        let run = self.bridge_run(id, true)?;
        let lease = self
            .bridge_lease(id, &run)?
            .ok_or_else(|| format!("{id}'s host-build bridge run is served already"))?;
        let held = self.state_root.join("held");
        let ours = format!("{}.", short_dir_name(id));
        let mine = format!("{ours}{run}.host-build.lock");
        for e in std::fs::read_dir(&held).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let old = name.starts_with(&ours) && name.ends_with(".host-build.lock") && name != mine;
            if old && matches!(held_files::try_hold(&e.path()), Ok(Some(_))) {
                let _ = std::fs::remove_file(e.path());
            }
        }
        Ok(lease)
    }

    pub(crate) fn serves_old_bridge_run(&self, id: &ProfileId) -> bool {
        let served = self.bridges.served.lock().unwrap_or_else(PoisonError::into_inner);
        served
            .get(id)
            .is_some_and(|b| self.current_bridge_run(id).ok().flatten().as_deref() != Some(b.run.as_str()))
    }

    pub(crate) fn could_serve_bridge(&self, id: &ProfileId) -> bool {
        if !self.serves_vault
            || self
                .bridges
                .planner
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_none()
        {
            return false;
        }
        match self.current_bridge_run(id) {
            Ok(Some(run)) => matches!(self.bridge_lease(id, &run), Ok(Some(_))),
            Ok(None) => true,
            Err(_) => false,
        }
    }
}
