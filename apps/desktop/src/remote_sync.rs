//! Coalesces project sync updates from server machines and publishes affected
//! profile rows to the UI without flooding the main window.

use std::collections::BTreeSet;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};

use crate::Shared;
use crate::profile_rows::Scope;

/// Short settle window to batch bursts of sync status updates into one publish.
const SETTLE: Duration = Duration::from_millis(40);

/// Registers the remote project sync observer on `app`'s server runtime and
/// spawns the single coalescing publisher thread.
pub fn start(app: AppHandle) {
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
