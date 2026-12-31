//! Regression tests for guest snapshot restore completion and blocking rules.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use std::collections::BTreeSet;
use std::fs;

use anclav_sync::{Changes, Engine, Stop};

mod common;
use common::{Pair, read, touch, write};

#[test]
fn restore_clears_with_permanent_skips_so_guest_edits_and_deletions_sync_cleanly() {
    let mut p = Pair::new();
    p.project.limits.max_file = 32;
    write(&p.host.join("notes.txt"), "current");
    write(&p.host.join("remove_me.txt"), "drop me");
    write(&p.host.join(".mcp.json"), "host-mcp");
    write(&p.host.join("big.bin"), &"x".repeat(64));

    let mut engine = Engine::new(p.project.clone());
    let mut conn = p.conn();
    Pair::settle(&mut engine, &mut conn);
    engine.finished(true);
    drop((engine, conn));

    // Restore an older guest snapshot with an unaccepted review change alongside the too-large file.
    write(&p.guest().join("notes.txt"), "snapshot");
    touch(&p.guest().join("notes.txt"), 2_100_000_000);
    fs::remove_file(p.guest().join("remove_me.txt")).unwrap();
    write(&p.guest().join(".mcp.json"), "guest-mcp");

    p.project.binding = anclav_domain::Project::binding_after_restore(&p.project.binding, 1);
    let mut engine = Engine::new(p.project.clone());
    let mut conn = p.conn();
    Pair::settle(&mut engine, &mut conn);
    assert_eq!(engine.status().error, None);
    assert_eq!(engine.status().too_large, 1);
    assert_eq!(engine.status().review.len(), 1);
    assert_eq!(read(&p.host.join("notes.txt")), "current");
    assert_eq!(read(&p.guest().join("notes.txt")), "current");
    assert_eq!(read(&p.guest().join("remove_me.txt")), "drop me");
    assert_eq!(engine.status().conflicts.len(), 1);

    // Subsequent guest edits and deletions must apply cleanly without conflict copies or resurrection.
    write(&p.guest().join("notes.txt"), "guest edit after restore");
    touch(&p.guest().join("notes.txt"), 1_500_000_000);
    fs::remove_file(p.guest().join("remove_me.txt")).unwrap();
    Pair::settle(&mut engine, &mut conn);
    assert_eq!(read(&p.host.join("notes.txt")), "guest edit after restore");
    assert!(!p.host.join("remove_me.txt").exists());
    assert_eq!(engine.status().conflicts.len(), 1);
}

#[test]
fn guest_edit_immediately_after_first_clean_restore_pass_syncs_without_conflict() {
    let mut p = Pair::new();
    write(&p.host.join("notes.txt"), "current");
    touch(&p.host.join("notes.txt"), 1_800_000_000);
    write(&p.host.join("keep.txt"), "keep");

    let mut engine = Engine::new(p.project.clone());
    let mut conn = p.conn();
    Pair::settle(&mut engine, &mut conn);
    engine.finished(true);
    drop((engine, conn));

    write(&p.guest().join("notes.txt"), "snapshot");
    touch(&p.guest().join("notes.txt"), 1_600_000_000);
    fs::remove_file(p.guest().join("keep.txt")).unwrap();

    p.project.binding = anclav_domain::Project::binding_after_restore(&p.project.binding, 1);
    let mut engine = Engine::new(p.project.clone());
    let mut conn = p.conn();
    let first = engine
        .cycle(&mut conn, 1_796_743_812, Changes::All, Changes::All)
        .unwrap();
    assert!(first.changes > 0);
    assert_eq!(first.refused, 0);
    assert_eq!(read(&p.host.join("notes.txt")), "current");
    assert_eq!(read(&p.guest().join("notes.txt")), "current");
    assert_eq!(read(&p.guest().join("keep.txt")), "keep");
    assert_eq!(engine.status().conflicts.len(), 1);

    // Edit and delete on the guest before any second quiet cycle runs.
    write(&p.guest().join("notes.txt"), "guest next edit");
    touch(&p.guest().join("notes.txt"), 1_500_000_000);
    fs::remove_file(p.guest().join("keep.txt")).unwrap();
    let paths = BTreeSet::from(["notes.txt".to_owned(), "keep.txt".to_owned()]);
    let next = engine
        .cycle(&mut conn, 1_796_743_813, Changes::Nothing, Changes::Paths(paths))
        .unwrap();
    assert_eq!(next.refused, 0);
    assert_eq!(read(&p.host.join("notes.txt")), "guest next edit");
    assert!(!p.host.join("keep.txt").exists());
    assert_eq!(engine.status().conflicts.len(), 1);
}

#[test]
fn restore_blocked_ignores_git_never_paths_and_preserves_base_when_blocked() {
    // Part 1: `.git/index.lock` (GitKind::Never) must not block a restore.
    let mut p = Pair::new();
    write(&p.host.join(".git/HEAD"), "ref: refs/heads/main\n");
    write(&p.host.join("notes.txt"), "current");
    let mut engine = Engine::new(p.project.clone());
    let mut conn = p.conn();
    Pair::settle(&mut engine, &mut conn);
    engine.finished(true);
    drop((engine, conn));

    write(&p.host.join(".git/index.lock"), "lock");
    fs::create_dir_all(p.guest().join(".git/index.lock")).unwrap();
    write(&p.guest().join("notes.txt"), "snapshot");
    p.project.binding = anclav_domain::Project::binding_after_restore(&p.project.binding, 1);
    let mut engine = Engine::new(p.project.clone());
    Pair::settle(&mut engine, &mut p.conn());
    assert_eq!(engine.status().error, None);
    assert_eq!(read(&p.host.join("notes.txt")), "current");
    assert_eq!(read(&p.guest().join("notes.txt")), "current");

    // Part 2: When blocked by a real file-vs-directory clash, the base is not wiped yet.
    let mut p2 = Pair::new();
    write(&p2.host.join("notes"), "current");
    let mut engine = Engine::new(p2.project.clone());
    let mut conn = p2.conn();
    Pair::settle(&mut engine, &mut conn);
    engine.finished(true);
    drop((engine, conn));

    fs::remove_file(p2.guest().join("notes")).unwrap();
    write(&p2.guest().join("notes/child"), "snapshot");
    p2.project.binding = anclav_domain::Project::binding_after_restore(&p2.project.binding, 1);
    let mut engine = Engine::new(p2.project.clone());
    let mut conn = p2.conn();
    engine.cycle(&mut conn, 0, Changes::All, Changes::All).unwrap();
    assert_eq!(
        engine.status().error,
        Some(Stop::BothChanged {
            path: "notes".to_owned()
        })
    );

    // Replacing the host folder while blocked must still be caught against the preserved base.
    fs::rename(&p2.host, p2.host.with_file_name("real-folder")).unwrap();
    write(&p2.host.join("unrelated"), "other project");
    engine.cycle(&mut conn, 0, Changes::All, Changes::All).unwrap();
    assert_eq!(engine.status().error, Some(Stop::FolderReplaced));
    assert!(!p2.guest().join("unrelated").exists());
}
