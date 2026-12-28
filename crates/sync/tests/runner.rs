//! The runner with both watchers: changes go across on their notices alone, and a
//! stop syncs what was just written before it answers.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use std::fs;
use std::io;
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::{Duration, Instant};

use anclav_sync::{Limits, Project, WORK_DIR, Wake, run, serve};

/// How long a guest that always breaks is left to be connected to.
const BROKEN_FOR: Duration = Duration::from_millis(2500);
/// Longer than the runner's catch-up read after a connect.
const CATCH_UP_PASSED: Duration = Duration::from_secs(2);
/// Upper bound for a watcher start or sync cycle under a loaded Mac.
const WAIT_LIMIT: Duration = Duration::from_secs(20);
/// Upper bound for the first reconnect retry (1 s pause plus scheduling slack).
const RETRY_LIMIT: Duration = Duration::from_secs(5);
/// Upper bound for `Wake::Stop` to interrupt a 2 s backoff pause.
const STOP_LIMIT: Duration = Duration::from_secs(1);
const POLL: Duration = Duration::from_millis(10);
const WAKE_BURST: usize = 5;
const WAKE_GAP: Duration = Duration::from_millis(50);

/// Serialises runner tests: macOS `fseventsd` queues concurrent watcher starts
/// under load, which otherwise pushes parallel tests past [`WAIT_LIMIT`].
static ONE_RUNNER: Mutex<()> = Mutex::new(());

fn one_runner() -> MutexGuard<'static, ()> {
    ONE_RUNNER.lock().unwrap_or_else(PoisonError::into_inner)
}

fn wait_until(limit: Duration, what: &str, mut ready: impl FnMut() -> bool) {
    let started = Instant::now();
    while !ready() {
        assert!(started.elapsed() < limit, "{what}");
        std::thread::sleep(POLL);
    }
}

fn project(root: &Path, host: &Path, guest: &Path) -> Project {
    Project {
        name: "proj".into(),
        host_dir: host.to_owned(),
        guest_dir: guest.to_string_lossy().into_owned(),
        ignore: vec![],
        markers: vec![],
        state_file: root.join("state.json"),
        binding: "b".into(),
        limits: Limits {
            min_free: 0,
            ..Limits::default()
        },
        keep_git_identity: false,
        unsynced_marker: None,
    }
}

fn wait_for(path: &Path, text: &str) -> Duration {
    let t = Instant::now();
    while fs::read_to_string(path).ok().as_deref() != Some(text) {
        assert!(t.elapsed() < WAIT_LIMIT, "{} never arrived", path.display());
        std::thread::sleep(Duration::from_millis(2));
    }
    t.elapsed()
}

#[test]
fn notices_drive_the_sync_and_a_stop_finishes_it() {
    let _one = one_runner();
    let dirs = tempfile::tempdir().unwrap();
    let root = dirs.path().canonicalize().unwrap();
    let host = root.join("host/proj");
    let home = root.join("guest");
    fs::create_dir_all(&host).unwrap();
    fs::create_dir_all(&home).unwrap();
    let guest = home.join(WORK_DIR).join("proj");
    let mut project = project(&root, &host, &guest);
    // An earlier stop that did not finish left its plain marker.
    let marker = root.join("proj.unsynced");
    fs::write(&marker, "").unwrap();
    project.unsynced_marker = Some(marker.clone());
    let dial = move || {
        let (a, b) = UnixStream::pair()?;
        let h = home.clone();
        std::thread::spawn(move || {
            let out = b.try_clone().unwrap();
            let _ = serve(b, out, &h);
        });
        Ok(a)
    };
    let (tx, rx) = mpsc::channel();
    let wake = tx.clone();
    let runner = std::thread::spawn(move || run(project, dial, &wake, &rx, |_| {}));

    // Written while the watchers start: the catch-up read finds it.
    fs::write(host.join("first.txt"), "1").unwrap();
    eprintln!("host -> guest: {:?}", wait_for(&guest.join("first.txt"), "1"));
    fs::write(guest.join("back.txt"), "2").unwrap();
    eprintln!("guest -> host: {:?}", wait_for(&host.join("back.txt"), "2"));

    // Many files just before the stop: the last sync takes them all.
    fs::create_dir_all(guest.join("many")).unwrap();
    for i in 0..2000 {
        fs::write(guest.join(format!("many/{i}.txt")), i.to_string()).unwrap();
    }
    let (done_tx, done_rx) = mpsc::channel();
    tx.send(Wake::Finish(done_tx)).unwrap();
    assert!(
        done_rx.recv_timeout(Duration::from_secs(60)).unwrap(),
        "the last sync finished"
    );
    runner.join().unwrap();
    assert_eq!(fs::read_dir(host.join("many")).unwrap().count(), 2000);
    let state = fs::read_to_string(root.join("state.json")).unwrap();
    assert!(state.contains(r#""last_sync_complete":true"#));
    assert!(!marker.exists(), "a finished sync clears the plain marker");
}

#[test]
fn a_guest_watch_that_ends_is_started_again() {
    let _one = one_runner();
    let dirs = tempfile::tempdir().unwrap();
    let root = dirs.path().canonicalize().unwrap();
    let host = root.join("host/proj");
    let home = root.join("guest");
    fs::create_dir_all(&host).unwrap();
    fs::create_dir_all(&home).unwrap();
    let guest = home.join(WORK_DIR).join("proj");
    // The guest's side of each stream, in the order dialled: cycles, then notices.
    let streams: Arc<Mutex<Vec<UnixStream>>> = Arc::default();
    let kept = Arc::clone(&streams);
    let dial = move || {
        let (a, b) = UnixStream::pair()?;
        kept.lock().unwrap().push(b.try_clone()?);
        let h = home.clone();
        std::thread::spawn(move || {
            let out = b.try_clone().unwrap();
            let _ = serve(b, out, &h);
        });
        Ok(a)
    };
    let (tx, rx) = mpsc::channel();
    let wake = tx.clone();
    let project = project(&root, &host, &guest);
    let runner = std::thread::spawn(move || run(project, dial, &wake, &rx, |_| {}));

    fs::write(host.join("first.txt"), "1").unwrap();
    wait_for(&guest.join("first.txt"), "1");
    // Past the catch-up read, the guest's watch goes away (its server ended).
    std::thread::sleep(CATCH_UP_PASSED);
    streams.lock().unwrap()[1].shutdown(Shutdown::Both).unwrap();
    fs::write(guest.join("after.txt"), "2").unwrap();
    // Without a new watch it would wait for the next full read, minutes later.
    let took = wait_for(&host.join("after.txt"), "2");
    eprintln!("guest -> host after a lost watch: {took:?}");

    tx.send(Wake::Stop).unwrap();
    runner.join().unwrap();
}

#[test]
fn a_link_that_keeps_breaking_is_made_again_slowly() {
    let _one = one_runner();
    let dirs = tempfile::tempdir().unwrap();
    let root = dirs.path().canonicalize().unwrap();
    let host = root.join("host/proj");
    let home = root.join("guest");
    fs::create_dir_all(&host).unwrap();
    fs::create_dir_all(&home).unwrap();
    let guest = home.join(WORK_DIR).join("proj");
    // A guest whose every stream breaks as soon as it is made.
    let dials = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&dials);
    let dial = move || {
        counted.fetch_add(1, Ordering::SeqCst);
        let (a, b) = UnixStream::pair()?;
        let h = home.clone();
        std::thread::spawn(move || {
            let breaker = b.try_clone().unwrap();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(20));
                let _ = breaker.shutdown(Shutdown::Both);
            });
            let out = b.try_clone().unwrap();
            let _ = serve(b, out, &h);
        });
        Ok(a)
    };
    let (tx, rx) = mpsc::channel();
    let wake = tx.clone();
    let project = project(&root, &host, &guest);
    let runner = std::thread::spawn(move || run(project, dial, &wake, &rx, |_| {}));

    // Wait for the runner to make its first dial before timing the backoff window.
    wait_until(WAIT_LIMIT, "never started", || dials.load(Ordering::SeqCst) > 0);
    std::thread::sleep(BROKEN_FOR);
    let made = dials.load(Ordering::SeqCst);
    tx.send(Wake::Stop).unwrap();
    runner.join().unwrap();
    // Two streams per link; the pauses are 1 s, then 2 s: a few links in this time.
    assert!(made <= 8, "{made} streams in {BROKEN_FOR:?}: a busy loop");
    assert!(made >= 2, "never connected ({made} streams)");
}

#[test]
fn unreachable_guest_backs_off_across_wakes_and_stops_promptly() {
    let _one = one_runner();
    let dirs = tempfile::tempdir().unwrap();
    let root = dirs.path().canonicalize().unwrap();
    let host = root.join("host/proj");
    let home = root.join("guest");
    fs::create_dir_all(&host).unwrap();
    fs::create_dir_all(&home).unwrap();
    let guest = home.join(WORK_DIR).join("proj");
    let attempts = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&attempts);
    let dial = move || -> io::Result<UnixStream> {
        counted.fetch_add(1, Ordering::SeqCst);
        Err(io::Error::new(io::ErrorKind::ConnectionRefused, "down"))
    };
    let (tx, rx) = mpsc::channel();
    let wake = tx.clone();
    let project = project(&root, &host, &guest);
    let runner = std::thread::spawn(move || run(project, dial, &wake, &rx, |_| {}));

    // Attempt 1 runs at once (1 s pause); attempt 2 follows after 1 s (2 s pause).
    wait_until(WAIT_LIMIT, "never started", || {
        attempts.load(Ordering::SeqCst) >= 1
    });
    wait_until(RETRY_LIMIT, "never retried", || {
        attempts.load(Ordering::SeqCst) >= 2
    });
    // Host wakes during the 2 s pause must not trigger early reconnects.
    for _ in 0..WAKE_BURST {
        tx.send(Wake::Host(None)).unwrap();
        std::thread::sleep(WAKE_GAP);
    }
    assert_eq!(attempts.load(Ordering::SeqCst), 2, "wakes bypassed backoff");

    // Stop must end the runner immediately rather than waiting out the 2 s pause.
    let stopping = Instant::now();
    tx.send(Wake::Stop).unwrap();
    runner.join().unwrap();
    assert!(
        stopping.elapsed() < STOP_LIMIT,
        "stop waited {:?} for backoff",
        stopping.elapsed()
    );
}

/// Stop through the real sync server, then check both forms of the deletion guard.
fn finish_project(root: &Path, complete: bool) {
    let host = root.join("host");
    let home = root.join("guest");
    let guest = home.join(WORK_DIR).join("proj");
    let mut project = project(root, &host, &guest);
    let marker = root.join("proj.unsynced");
    project.unsynced_marker = Some(marker.clone());
    let dial = move || {
        let (a, b) = UnixStream::pair()?;
        let home = home.clone();
        std::thread::spawn(move || {
            let _ = serve(b.try_clone().unwrap(), b, &home);
        });
        Ok(a)
    };
    let (tx, rx) = mpsc::channel();
    let (done, result) = mpsc::channel();
    // Finish on an established connection. Even a full rescan then returns
    // TreeChanges, with no changed entries for a file that is still unreadable.
    let finish = std::cell::Cell::new(Some(done));
    run(project, dial, &tx, &rx, |_| {
        if let Some(done) = finish.take() {
            tx.send(Wake::Finish(done)).unwrap();
        }
    });
    assert_eq!(result.recv().unwrap(), complete);
    let state = anclav_sync::state::State::load(&root.join("state.json"), "b");
    assert_eq!(state.last_sync_complete, Some(complete));
    assert_eq!(marker.exists(), !complete);
}

#[test]
fn an_unreadable_guest_file_keeps_the_delete_guard_until_it_lands() {
    use std::os::unix::fs::PermissionsExt;

    let _one = one_runner();
    let dirs = tempfile::tempdir().unwrap();
    let root = dirs.path();
    let guest = root.join("guest").join(WORK_DIR).join("proj");
    fs::create_dir_all(&guest).unwrap();
    fs::create_dir(root.join("host")).unwrap();
    let file = guest.join("draft.txt");
    fs::write(&file, "only in guest").unwrap();
    std::os::unix::fs::symlink("/outside", guest.join("link")).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::File::open(&file).is_ok() {
        return; // A privileged test process can still read it.
    }
    finish_project(root, false);
    assert!(!root.join("host/draft.txt").exists());
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    finish_project(root, true);
    assert_eq!(
        fs::read_to_string(root.join("host/draft.txt")).unwrap(),
        "only in guest"
    );
}

#[test]
fn a_guest_name_clash_keeps_the_delete_guard_until_renamed() {
    let _one = one_runner();
    let dirs = tempfile::tempdir().unwrap();
    let root = dirs.path();
    let guest = root.join("guest").join(WORK_DIR).join("proj");
    fs::create_dir_all(&guest).unwrap();
    fs::create_dir(root.join("host")).unwrap();
    fs::write(guest.join("Report.txt"), "first").unwrap();
    if guest.join("report.txt").exists() {
        return; // The test volume itself is case insensitive.
    }
    fs::write(guest.join("report.txt"), "second").unwrap();
    finish_project(root, false);
    assert!(!root.join("host/Report.txt").exists());
    fs::rename(guest.join("report.txt"), guest.join("second.txt")).unwrap();
    finish_project(root, true);
    assert_eq!(fs::read_to_string(root.join("host/Report.txt")).unwrap(), "first");
    assert_eq!(
        fs::read_to_string(root.join("host/second.txt")).unwrap(),
        "second"
    );
}

#[test]
fn intentionally_excluded_files_and_external_links_do_not_block_a_stop() {
    let _one = one_runner();
    let dirs = tempfile::tempdir().unwrap();
    let root = dirs.path();
    let guest = root.join("guest").join(WORK_DIR).join("proj");
    fs::create_dir_all(guest.join("target")).unwrap();
    fs::create_dir(root.join("host")).unwrap();
    fs::write(guest.join("target/output"), "ignored").unwrap();
    std::os::unix::fs::symlink("/outside", guest.join("link")).unwrap();
    finish_project(root, true);
    assert_eq!(fs::read_dir(root.join("host")).unwrap().count(), 0);
}

#[test]
fn an_unreadable_host_path_keeps_the_guard_for_new_guest_work() {
    use std::os::unix::fs::PermissionsExt;

    let _one = one_runner();
    for blocked in ["src/draft.txt", "src"] {
        let dirs = tempfile::tempdir().unwrap();
        let root = dirs.path();
        let host = root.join("host");
        let guest = root.join("guest").join(WORK_DIR).join("proj");
        fs::create_dir_all(host.join("src")).unwrap();
        fs::write(host.join("src/draft.txt"), "original").unwrap();
        finish_project(root, true);
        let path = host.join(blocked);
        let permissions = fs::metadata(&path).unwrap().permissions();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::File::open(host.join("src/draft.txt")).is_ok() {
            continue; // Privileged processes can still read the host file.
        }

        // An unchanged copy is already in the last agreed tree.
        finish_project(root, true);
        fs::write(guest.join("src/draft.txt"), "new guest work").unwrap();
        finish_project(root, false);
        fs::set_permissions(&path, permissions).unwrap();
        assert_eq!(
            fs::read_to_string(host.join("src/draft.txt")).unwrap(),
            "original"
        );
        finish_project(root, true);
        assert_eq!(
            fs::read_to_string(host.join("src/draft.txt")).unwrap(),
            "new guest work"
        );
    }
}
