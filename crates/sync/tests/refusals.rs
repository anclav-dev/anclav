//! What the sync does when a side cannot take changes: a project folder that
//! went, and a change one side refuses for good.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use anclav_sync::retry::{FIRST_WAIT, Refused};
use anclav_sync::{Changes, Engine, Stop};

mod common;
use common::{Pair, read, write};

#[test]
fn a_project_folder_that_goes_deletes_nothing_in_the_machine_and_resumes_when_back() {
    let p = Pair::new();
    write(&p.host.join("src/a.rs"), "a");
    write(&p.host.join("b.txt"), "b");
    let mut engine = Engine::new(p.project.clone());
    let mut conn = p.conn();
    Pair::settle(&mut engine, &mut conn);

    // Renamed in Finder (or its disk ejected): every read finds nothing.
    let away = p.host.with_file_name("proj-old");
    fs::rename(&p.host, &away).unwrap();
    for _ in 0..3 {
        engine.cycle(&mut conn, 0, Changes::All, Changes::All).unwrap();
    }
    assert_eq!(engine.status().error, Some(Stop::FolderGone));
    assert_eq!(
        read(&p.guest().join("src/a.rs")),
        "a",
        "nothing deleted in the machine"
    );
    assert!(engine.next_try().is_some(), "it looks again by itself");

    // An empty folder in its place is not the project either.
    fs::create_dir(&p.host).unwrap();
    engine.cycle(&mut conn, 0, Changes::All, Changes::All).unwrap();
    assert_eq!(engine.status().error, Some(Stop::FolderGone));
    assert_eq!(read(&p.guest().join("b.txt")), "b");

    fs::remove_dir(&p.host).unwrap();
    fs::rename(&away, &p.host).unwrap();
    Pair::settle(&mut engine, &mut conn);
    assert_eq!(engine.status().error, None);
    assert_eq!(read(&p.guest().join("src/a.rs")), "a");
    assert!(
        engine.status().conflicts.is_empty(),
        "no conflicts on the way back"
    );
}

#[test]
fn a_change_the_machine_refuses_for_good_waits_and_says_why() {
    let p = Pair::new();
    write(&p.host.join("ro/keep.txt"), "k");
    let mut engine = Engine::new(p.project.clone());
    let mut conn = p.conn();
    Pair::settle(&mut engine, &mut conn);

    // A folder in the machine its user may not write.
    let ro = p.guest().join("ro");
    fs::set_permissions(&ro, fs::Permissions::from_mode(0o555)).unwrap();
    write(&p.host.join("ro/new.txt"), "n");
    let first = engine
        .cycle(
            &mut conn,
            0,
            Changes::Paths(BTreeSet::from(["ro/new.txt".to_owned()])),
            Changes::Nothing,
        )
        .unwrap();
    assert_eq!(first.refused, 1);
    let Some(Stop::Refused(told)) = engine.status().error.clone() else {
        panic!("the refusal is told: {:?}", engine.status().error);
    };
    assert_eq!(
        (told.path.as_str(), told.on_guest, told.kind),
        ("ro/new.txt", true, Refused::NotWritable)
    );
    let wait = engine.next_try().unwrap();
    assert!(
        wait > Duration::from_millis(500) && wait <= FIRST_WAIT,
        "{wait:?}"
    );
    // Before its wait, a cycle does not send it again.
    let again = engine
        .cycle(&mut conn, 0, Changes::Nothing, Changes::Nothing)
        .unwrap();
    assert_eq!(again.changes, 0);
    // Nor a full read (every 10 s where the machine cannot watch): the path is
    // as it was on both sides.
    let full = engine.cycle(&mut conn, 0, Changes::All, Changes::All).unwrap();
    assert_eq!(full.changes, 0, "not sent again before its wait");
    assert!(matches!(engine.status().error, Some(Stop::Refused(_))));
    fs::set_permissions(&ro, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn a_retried_refusal_clears_error_and_retry_timer_once_it_succeeds() {
    let p = Pair::new();
    write(&p.host.join("ro/keep.txt"), "k");
    let mut engine = Engine::new(p.project.clone());
    let mut conn = p.conn();
    Pair::settle(&mut engine, &mut conn);

    let ro = p.guest().join("ro");
    fs::set_permissions(&ro, fs::Permissions::from_mode(0o555)).unwrap();
    write(&p.host.join("ro/new.txt"), "n");
    let first = engine
        .cycle(
            &mut conn,
            0,
            Changes::Paths(BTreeSet::from(["ro/new.txt".to_owned()])),
            Changes::Nothing,
        )
        .unwrap();
    assert_eq!(first.refused, 1);
    assert!(matches!(engine.status().error, Some(Stop::Refused(_))));
    assert!(engine.next_try().is_some());

    // Restore write permission and wait until the lasting refusal is due, then
    // retry with no watcher notice: the retry succeeds and clears status + timer.
    fs::set_permissions(&ro, fs::Permissions::from_mode(0o755)).unwrap();
    std::thread::sleep(FIRST_WAIT + Duration::from_millis(50));
    let retried = engine
        .cycle(&mut conn, 0, Changes::Nothing, Changes::Nothing)
        .unwrap();
    assert_eq!(retried.changes, 1);
    assert_eq!(retried.refused, 0);
    assert_eq!(read(&p.guest().join("ro/new.txt")), "n");
    assert_eq!(engine.status().error, None);
    assert_eq!(engine.next_try(), None);
}
