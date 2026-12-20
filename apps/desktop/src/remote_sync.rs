//! Coalesces project sync updates from server machines and publishes affected
//! profile rows to the UI without flooding the main window.

use std::collections::BTreeSet;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use anclav_remote::BridgeObserver;
use tauri::Manager;
use crate::AppHandle;

use crate::Shared;
use crate::profile_rows::Scope;

/// Short settle window to batch bursts of sync status updates into one publish.
const SETTLE: Duration = Duration::from_millis(40);

#[derive(Debug, Clone, Copy)]
enum BridgeSignal {
    Asks,
    Runs,
}

struct RemoteToolsObserver {
    tx: mpsc::Sender<BridgeSignal>,
}

impl BridgeObserver for RemoteToolsObserver {
    fn on_asks_changed(&self) {
        let _ = self.tx.send(BridgeSignal::Asks);
    }

    fn on_runs_changed(&self) {
        let _ = self.tx.send(BridgeSignal::Runs);
    }
}

/// Registers the remote project sync observer and instant Computer Tools bridge
/// observer on `app`'s server runtime.
pub fn start(app: AppHandle) {
    start_sync_observer(app.clone());
    start_tools_observer(app);
}

fn start_sync_observer(app: AppHandle) {
    let (tx, rx) = mpsc::channel::<String>();
    let worker = app.clone();
    let spawned = std::thread::Builder::new()
        .name("remote-sync-ui".into())
        .spawn(move || run(&worker, &rx));
    if let Err(e) = spawned {
        eprintln!("anclav: remote sync observer did not start: {e}");
        return;
    }
    app.state::<Shared>()
        .core
        .runtime
        .server()
        .set_sync_observer(move |id| {
            let _ = tx.send(id.to_string());
        });
}

fn start_tools_observer(app: AppHandle) {
    let (tx, rx) = mpsc::channel::<BridgeSignal>();
    let worker = app.clone();
    let spawned = std::thread::Builder::new()
        .name("remote-tools-ui".into())
        .spawn(move || run_tools(&worker, &rx));
    if let Err(e) = spawned {
        eprintln!("anclav: remote tools observer did not start: {e}");
        return;
    }
    app.state::<Shared>()
        .core
        .runtime
        .server()
        .set_tools_observer(Arc::new(RemoteToolsObserver { tx }));
}

fn run_tools(app: &AppHandle, rx: &mpsc::Receiver<BridgeSignal>) {
    while let Ok(first) = rx.recv() {
        let mut asks = matches!(first, BridgeSignal::Asks);
        let mut runs = matches!(first, BridgeSignal::Runs);
        while let Ok(next) = rx.try_recv() {
            asks |= matches!(next, BridgeSignal::Asks);
            runs |= matches!(next, BridgeSignal::Runs);
        }
        let shared = app.state::<Shared>();
        crate::computer_tools_asks::sync_remote_bridges(app, &shared, asks, runs);
    }
}

fn run(app: &AppHandle, rx: &mpsc::Receiver<String>) {
    while let Ok(first) = rx.recv() {
        let mut ids = BTreeSet::new();
        ids.insert(first);
        let deadline = Instant::now() + SETTLE;
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            if left.is_zero() {
                break;
            }
            match rx.recv_timeout(left) {
                Ok(id) => {
                    ids.insert(id);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => break,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
        let shared = app.state::<Shared>();
        shared
            .machines
            .publish(app, &shared.core, &Scope::Only(ids.into_iter().collect()));
    }
}
