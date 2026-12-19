#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use anclav_domain::{Fault, ProfileId, REPORT_PATHS, SyncLimits};
use anclav_sync::{Status, Wake};
use anclav_vmm_protocol::{ProjectSpec, SYNC_SOCKET};

use super::report::reported;
use super::spawn::SYNC_LOCK;
use super::{RemoteSync, unsynced};

fn spec(name: &str, host_path: PathBuf) -> ProjectSpec {
    ProjectSpec {
        name: name.to_owned(),
        host_path,
        guest_path: format!("/home/user/work/{name}"),
        ignore: vec![],
        binding: "bind-1".into(),
        allow_private_keys: false,
        limits: SyncLimits::default(),
        keep_git_identity: false,
    }
}

fn pid(s: &str) -> ProfileId {
    ProfileId::try_from(s).unwrap()
}

#[test]
fn empty_host_markers_fails_closed_with_no_account_and_never_connects() {
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let sock_dir = dir.path().join("sock");
    let state_dir = dir.path().join("state");
    let host_dir = dir.path().join("host");
    std::fs::create_dir_all(&sock_dir).unwrap();
    std::fs::create_dir_all(&host_dir).unwrap();

    let listener = UnixListener::bind(sock_dir.join(SYNC_SOCKET)).unwrap();
    listener.set_nonblocking(true).unwrap();

    let sync = Arc::new(RemoteSync::new(Vec::new()));
    let id = pid("work");
    sync.set(&id, &sock_dir, &state_dir, vec![spec("app", host_dir)]);

    let statuses = sync.statuses(&id);
    assert_eq!(statuses.len(), 1);
    assert_eq!(statuses[0].name, "app");
    let report = statuses[0].report.as_ref().unwrap();
    assert_eq!(report.fault, Some(Fault::NoAccount));

    // Must never touch sync.sock when host_markers is empty.
    let err = listener.accept().unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::WouldBlock);
    assert!(!state_dir.exists(), "must not create state dir on NoAccount");
}

#[test]
fn invalid_project_name_is_rejected_before_creating_state_file() {
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let sock_dir = dir.path().join("sock");
    let state_dir = dir.path().join("state");
    let host_dir = dir.path().join("host");
    std::fs::create_dir_all(&sock_dir).unwrap();
    std::fs::create_dir_all(&host_dir).unwrap();

    let sync = Arc::new(RemoteSync::new(vec!["/Users/alice".into(), "alice".into()]));
    let id = pid("work");
    for bad in ["../escape", ".hidden", "", "a/b"] {
        sync.set(&id, &sock_dir, &state_dir, vec![spec(bad, host_dir.clone())]);
        let statuses = sync.statuses(&id);
        assert_eq!(statuses.len(), 1, "bad name {bad:?}");
        let report = statuses[0].report.as_ref().unwrap();
        assert_eq!(report.fault, Some(Fault::SyncFailed), "bad name {bad:?}");
    }
    assert!(!state_dir.exists(), "invalid name must never create state dir");
    assert!(!dir.path().join("sync-escape.json").exists());
}

#[test]
fn statuses_are_capped_while_report_keeps_all_paths_and_observer_dedups_without_holding_lock() {
    let sync = Arc::new(RemoteSync::new(vec!["/Users/alice".into()]));
    let id = pid("work");
    let calls = Arc::new(AtomicUsize::new(0));
    let sync_in_cb = Arc::clone(&sync);
    let calls_in_cb = Arc::clone(&calls);
    sync.set_observer(Arc::new(move |changed_id| {
        // Calling statuses() inside observer proves no internal mutex is held.
        let _ = sync_in_cb.statuses(changed_id);
        calls_in_cb.fetch_add(1, Ordering::SeqCst);
    }));

    // Insert a fake running entry so record_status accepts run_id = 1.
    let (tx, _rx) = std::sync::mpsc::channel();
    let (_done_tx, done_rx) = std::sync::mpsc::channel();
    {
        let mut state = sync.lock();
        state.running.entry(id.clone()).or_default().insert(
            "web".into(),
            super::Running {
                spec: spec("web", PathBuf::from("/tmp/web")),
                wake: tx,
                done: done_rx,
                run_id: 1,
                cycle: Arc::new(super::SyncCycle::default()),
            },
        );
    }

    let paths: Vec<String> = (0..50).map(|i| format!("conflict-{i}.txt")).collect();
    let status = Status {
        files: 50,
        conflicts: paths.clone(),
        ..Status::default()
    };
    let (capped, full) = reported("web", &status);
    sync.record_status(&id, "web", 1, capped.clone(), Some(full.clone()));
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let shown = sync.statuses(&id);
    assert_eq!(shown.len(), 1);
    let shown_report = shown[0].report.as_ref().unwrap();
    assert_eq!(shown_report.conflicts.len(), REPORT_PATHS);
    assert_eq!(shown_report.conflicts_total(), 50);
    assert_eq!(sync.report(&id, "web").unwrap().conflicts, paths);

    // Identical capped status must not re-fire observer.
    sync.record_status(&id, "web", 1, capped, Some(full));
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    // Stale run_id must be ignored.
    let changed = Status {
        files: 99,
        ..Status::default()
    };
    let (capped2, full2) = reported("web", &changed);
    sync.record_status(&id, "web", 999, capped2.clone(), Some(full2.clone()));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(sync.report(&id, "web").unwrap().files, 50);

    // Current run_id with changed status fires observer once more.
    sync.record_status(&id, "web", 1, capped2, Some(full2));
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(sync.report(&id, "web").unwrap().files, 99);
}

#[test]
fn unsynced_reads_only_state_files_with_last_sync_complete_false() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    std::fs::write(p.join("sync-zebra.json"), r#"{"last_sync_complete": false}"#).unwrap();
    std::fs::write(p.join("sync-alpha.json"), r#"{"last_sync_complete": false}"#).unwrap();
    std::fs::write(p.join("sync-clean.json"), r#"{"last_sync_complete": true}"#).unwrap();
    std::fs::write(p.join("sync-null.json"), r#"{"last_sync_complete": null}"#).unwrap();
    std::fs::write(p.join("sync-missing.json"), "{}").unwrap();
    std::fs::write(p.join("sync-corrupt.json"), b"not json").unwrap();
    std::fs::write(p.join("other.json"), r#"{"last_sync_complete": false}"#).unwrap();

    assert_eq!(unsynced(p), vec!["alpha", "zebra"]);
    assert!(unsynced(&p.join("nonexistent")).is_empty());
}

#[test]
fn overlapping_stop_guards_are_refcounted_and_block_reconcile_and_set() {
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let sock_dir = dir.path().join("sock");
    let state_dir = dir.path().join("state");
    let host_dir = dir.path().join("host");
    std::fs::create_dir_all(&sock_dir).unwrap();
    std::fs::create_dir_all(&host_dir).unwrap();

    let sync = Arc::new(RemoteSync::new(Vec::new()));
    let id = pid("work");
    {
        let g1 = sync.stopping(&id);
        let g2 = sync.stopping(&id);
        drop(g1);
        sync.reconcile(&id, &sock_dir, &state_dir, vec![spec("app", host_dir.clone())]);
        sync.set(&id, &sock_dir, &state_dir, vec![spec("app", host_dir.clone())]);
        assert!(sync.statuses(&id).is_empty(), "second guard still blocks");
        drop(g2);
    }
    sync.reconcile(&id, &sock_dir, &state_dir, vec![spec("app", host_dir)]);
    assert_eq!(sync.statuses(&id).len(), 1);
}

#[test]
fn concurrent_sync_lock_prevents_dual_supervisors_until_released() {
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let sock_dir = dir.path().join("sock");
    let state_dir = dir.path().join("state");
    let host_dir = dir.path().join("host");
    std::fs::create_dir_all(&sock_dir).unwrap();
    std::fs::create_dir_all(&host_dir).unwrap();

    let markers = vec!["/Users/alice".into(), "alice".into()];
    let a = Arc::new(RemoteSync::new(markers.clone()));
    let b = Arc::new(RemoteSync::new(markers));
    let id = pid("work");

    a.set(&id, &sock_dir, &state_dir, vec![spec("app", host_dir.clone())]);
    assert_eq!(a.statuses(&id).len(), 1);
    let lock_path = state_dir.join(SYNC_LOCK);
    let mode = std::fs::metadata(&lock_path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);

    // Second supervisor on the same state_dir gets WouldBlock and starts nothing.
    b.set(&id, &sock_dir, &state_dir, vec![spec("app", host_dir.clone())]);
    assert!(
        b.statuses(&id).is_empty(),
        "dual supervisor must not spawn threads"
    );

    // Once first supervisor stops, second can acquire sync.lock and supervise.
    a.stop_all(&id);
    b.set(&id, &sock_dir, &state_dir, vec![spec("app", host_dir)]);
    assert_eq!(b.statuses(&id).len(), 1);
    b.stop_all(&id);
}

#[test]
fn replacing_project_awaits_superseded_thread_exit_before_spawning_replacement() {
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let sock_dir = dir.path().join("sock");
    let state_dir = dir.path().join("state");
    let host_dir = dir.path().join("host");
    std::fs::create_dir_all(&sock_dir).unwrap();
    std::fs::create_dir_all(&host_dir).unwrap();

    let sync = Arc::new(RemoteSync::new(vec!["/Users/alice".into()]));
    let id = pid("work");
    let spec_v1 = spec("app", host_dir.clone());
    let mut spec_v2 = spec("app", host_dir);
    spec_v2.ignore = vec!["*.tmp".into()];

    let (wake_tx, wake_rx) = std::sync::mpsc::channel();
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    let exited = Arc::new(AtomicBool::new(false));
    let exited_worker = Arc::clone(&exited);
    let old_thread = std::thread::spawn(move || {
        assert!(matches!(wake_rx.recv().unwrap(), Wake::Stop));
        std::thread::sleep(Duration::from_millis(60));
        exited_worker.store(true, Ordering::SeqCst);
        drop(done_tx);
    });
    {
        let mut state = sync.lock();
        state.running.entry(id.clone()).or_default().insert(
            "app".into(),
            super::Running {
                spec: spec_v1,
                wake: wake_tx,
                done: done_rx,
                run_id: 1,
                cycle: Arc::new(super::SyncCycle::default()),
            },
        );
    }

    sync.set(&id, &sock_dir, &state_dir, vec![spec_v2.clone()]);
    assert!(
        exited.load(Ordering::SeqCst),
        "set() must await superseded thread exit before spawning replacement"
    );
    {
        let state = sync.lock();
        assert_eq!(state.running.get(&id).unwrap().get("app").unwrap().spec, spec_v2);
    }
    sync.stop_all(&id);
    old_thread.join().unwrap();
}

#[test]
fn stop_everything_clears_observer_and_inactive_mode_gives_clear_review_error() {
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let sock_dir = dir.path().join("sock");
    let state_dir = dir.path().join("state");
    let host_dir = dir.path().join("host");
    std::fs::create_dir_all(&sock_dir).unwrap();
    std::fs::create_dir_all(&host_dir).unwrap();

    let sync = Arc::new(RemoteSync::new(vec!["/Users/alice".into()]));
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    sync.set_observer(Arc::new(move |id| {
        let _ = tx.send(id.to_string());
    }));
    sync.stop_everything();
    assert!(
        rx.recv_timeout(Duration::from_millis(100)).is_err(),
        "clearing observer must close channel"
    );

    let cli = Arc::new(RemoteSync::inactive());
    let id = pid("work");
    cli.reconcile(&id, &sock_dir, &state_dir, vec![spec("app", host_dir.clone())]);
    cli.set(&id, &sock_dir, &state_dir, vec![spec("app", host_dir)]);
    assert!(cli.statuses(&id).is_empty());
    assert!(!state_dir.exists(), "inactive mode must never touch state_dir");
    let err = cli.look(&id, "app", ".mcp.json").unwrap_err();
    assert!(err.contains("not active in this process"), "{err}");
    assert!(err.contains("running anclav app"), "{err}");
}
