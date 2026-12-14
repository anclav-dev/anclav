use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier};

use super::*;

/// Long enough for the kernel to deliver what happened; nothing waits this long
/// when an event comes.
const AT_MOST: Duration = Duration::from_secs(2);
const QUIET: Duration = Duration::from_millis(150);
const WRITE_EVERY: Duration = Duration::from_millis(10);
const WRITER_STEPS: usize = 150;

fn machine(dir: &Path, id: &str) -> Targets {
    Targets {
        folders: vec![(dir.to_owned(), Some(id.into()))],
        logs: vec![
            (dir.join("net.log"), id.into()),
            (dir.join("net-refused.log"), id.into()),
        ],
        processes: vec![],
    }
}

fn append(path: &Path, text: &str) {
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
}

fn names(ids: &[&str]) -> HashSet<String> {
    ids.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn nothing_changing_wakes_nobody() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Watch::new().unwrap();
    w.set(&machine(dir.path(), "work")).unwrap();
    assert_eq!(w.wait(Some(QUIET)), Changes::default());
}

#[test]
fn a_replaced_status_file_is_a_change_of_its_machine_alone() {
    let root = tempfile::tempdir().unwrap();
    let (a, b) = (root.path().join("a"), root.path().join("b"));
    fs::create_dir_all(&a).unwrap();
    fs::create_dir_all(&b).unwrap();
    let mut t = machine(&a, "a");
    t.extend(&machine(&b, "b"));
    let mut w = Watch::new().unwrap();
    let first = w.set(&t).unwrap();
    assert_eq!(
        first.machines,
        names(&["a", "b"]),
        "newly watched: they may have changed before"
    );
    fs::write(a.join("status.tmp"), "{}").unwrap();
    fs::rename(a.join("status.tmp"), a.join("status.json")).unwrap();
    let changes = w.wait(Some(AT_MOST));
    assert_eq!(changes.machines, names(&["a"]));
    assert!(!changes.listing);
    assert!(changes.connections.is_empty());
    assert_eq!(w.wait(Some(QUIET)), Changes::default());
}

#[test]
fn growing_logs_name_their_profile_and_new_ones_are_picked_up() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("net.log");
    let t = machine(dir.path(), "work");
    // No logs yet: their folder tells when one appears, listing it watches it.
    let mut w = Watch::new().unwrap();
    w.set(&t).unwrap();
    append(&log, "first\n");
    assert!(w.wait(Some(AT_MOST)).machines.contains("work"));
    assert!(
        w.set(&t).unwrap().connections.contains("work"),
        "a log watched from now"
    );
    append(&log, "second\n");
    let changes = w.wait(Some(AT_MOST));
    assert!(changes.connections.contains("work"));
    assert!(changes.machines.is_empty());
    // Refusals have a log of their own.
    append(&dir.path().join("net-refused.log"), "refused\n");
    w.wait(Some(AT_MOST));
    w.set(&t).unwrap();
    append(&dir.path().join("net-refused.log"), "again\n");
    assert!(w.wait(Some(AT_MOST)).connections.contains("work"));
    // Moved aside for a new one: listing it again watches the new file.
    fs::rename(&log, dir.path().join("net.log.1")).unwrap();
    append(&log, "third\n");
    assert!(w.wait(Some(AT_MOST)).machines.contains("work"));
    w.set(&t).unwrap();
    append(&log, "fourth\n");
    assert!(w.wait(Some(AT_MOST)).connections.contains("work"));
}

#[test]
fn a_busy_log_does_not_hold_a_batch_open() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("net.log");
    append(&log, "start\n");
    let mut w = Watch::new().unwrap();
    w.set(&machine(dir.path(), "work")).unwrap();
    let start = Arc::new(Barrier::new(2));
    let stop = Arc::new(AtomicBool::new(false));
    let writer_done = Arc::new(AtomicBool::new(false));
    let writer = {
        let log = log.clone();
        let start = Arc::clone(&start);
        let stop = Arc::clone(&stop);
        let writer_done = Arc::clone(&writer_done);
        std::thread::spawn(move || {
            start.wait();
            for _ in 0..WRITER_STEPS {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                append(&log, "line\n");
                std::thread::sleep(WRITE_EVERY);
            }
            writer_done.store(true, Ordering::Release);
        })
    };
    start.wait();
    let began = Instant::now();
    let changes = w.wait(Some(AT_MOST));
    let took = began.elapsed();
    let still_writing = !writer_done.load(Ordering::Acquire);
    stop.store(true, Ordering::Relaxed);
    writer.join().unwrap();
    assert!(changes.connections.contains("work"));
    assert!(
        still_writing,
        "batch lasted {took:?} until the writer finished instead of closing at {BATCH_AT_MOST:?}"
    );
    assert!(
        took < AT_MOST,
        "a batch lasted {took:?} with a log written every {WRITE_EVERY:?}"
    );
}

#[test]
fn a_process_that_ends_is_a_change_and_one_already_gone_is_told_once() {
    let dir = tempfile::tempdir().unwrap();
    let mut child = Command::new("/bin/sleep").arg("30").spawn().unwrap();
    let mut gone = Command::new("/usr/bin/true").spawn().unwrap();
    gone.wait().unwrap();
    let mut w = Watch::new().unwrap();
    let mut t = machine(dir.path(), "work");
    t.processes = vec![(child.id(), "running".into()), (gone.id(), "ended".into())];
    let found = w.set(&t).unwrap();
    assert!(found.machines.contains("ended"), "no event would tell of it");
    // The other registrations stand: the running one's end and the folder.
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(w.wait(Some(AT_MOST)).machines, names(&["running"]));
    fs::write(dir.path().join("status.json"), "{}").unwrap();
    assert!(w.wait(Some(AT_MOST)).machines.contains("work"));
    // Listing them again (their run directories still name them) adds nothing.
    assert_eq!(w.set(&t).unwrap(), Changes::default());
    assert_eq!(w.wait(Some(QUIET)), Changes::default());
}

#[test]
fn a_place_that_cannot_be_watched_is_looked_at_instead() {
    let root = tempfile::tempdir().unwrap();
    let shut = root.path().join("shut");
    fs::create_dir_all(&shut).unwrap();
    fs::set_permissions(&shut, fs::Permissions::from_mode(0o000)).unwrap();
    let mut w = Watch::new().unwrap();
    w.recheck = Duration::from_millis(50);
    let only = Targets {
        folders: vec![(shut.clone(), Some("work".into()))],
        ..Targets::default()
    };
    w.set(&only).unwrap();
    assert_eq!(w.unwatched(), 1);
    let polled = w.wait(None);
    assert!(polled.machines.contains("work"), "{polled:?}");
    // Watchable again: watched, and no longer looked at.
    fs::set_permissions(&shut, fs::Permissions::from_mode(0o700)).unwrap();
    w.set(&only).unwrap();
    assert_eq!(w.unwatched(), 0);
    assert_eq!(w.wait(Some(QUIET)), Changes::default());
}

#[test]
fn watched_places_are_open_for_events_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Watch::new().unwrap();
    w.set(&machine(dir.path(), "work")).unwrap();
    let place = w.places.values().next().unwrap();
    let flags = rustix::fs::fcntl_getfl(&place.file).unwrap().bits();
    assert_ne!(flags & libc::O_EVTONLY.cast_unsigned(), 0);
}

#[test]
fn the_open_files_limit_is_raised_for_the_watches() {
    let limit = raise_file_limit().unwrap();
    let now = getrlimit(Resource::Nofile);
    assert_eq!(now.current, Some(limit));
    assert!(limit >= now.maximum.map_or(FILES_WANTED, |m| m.min(FILES_WANTED)));
}
