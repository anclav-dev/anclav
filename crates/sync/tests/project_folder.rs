//! What is at a project's path when it is not the folder the sync read: on the
//! Mac a share mounted again, a folder put back or another one in its place; in
//! the machine a folder an agent made anew.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use std::fs;
use std::path::Path;

use anclav_sync::{Changes, Engine, Stop};

mod common;
use common::{Pair, read, touch, write};

fn cycles(engine: &mut Engine, conn: &mut anclav_sync::client::Conn, n: usize) {
    for _ in 0..n {
        engine.cycle(conn, 0, Changes::All, Changes::All).unwrap();
    }
}

/// A copy of `from` at `to`: the same files, another folder.
fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap().flatten() {
        let target = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_tree(&e.path(), &target);
        } else {
            fs::copy(e.path(), target).unwrap();
        }
    }
}

fn synced(files: &[(&str, &str)]) -> (Pair, Engine, anclav_sync::client::Conn) {
    let p = Pair::new();
    for (path, text) in files {
        write(&p.host.join(path), text);
    }
    let mut engine = Engine::new(p.project.clone());
    let mut conn = p.conn();
    Pair::settle(&mut engine, &mut conn);
    (p, engine, conn)
}

#[test]
fn a_share_not_mounted_at_the_start_syncs_once_it_is() {
    let (p, mut engine, conn) = synced(&[("src/a.rs", "a"), ("b.txt", "b")]);
    engine.finished(true);
    drop((engine, conn));
    // The machine starts while the share is not mounted: an empty mount point.
    let real = p.host.with_file_name("real");
    fs::rename(&p.host, &real).unwrap();
    fs::create_dir(&p.host).unwrap();
    let mut engine = Engine::new(p.project.clone());
    let mut conn = p.conn();
    cycles(&mut engine, &mut conn, 2);
    assert_eq!(engine.status().error, Some(Stop::FolderGone));
    assert_eq!(
        read(&p.guest().join("src/a.rs")),
        "a",
        "nothing deleted in the machine"
    );

    // The share mounts: another folder (device, inode) with the project's files.
    fs::remove_dir(&p.host).unwrap();
    fs::rename(&real, &p.host).unwrap();
    write(&p.host.join("b.txt"), "edited on the Mac");
    Pair::settle(&mut engine, &mut conn);
    assert_eq!(engine.status().error, None);
    assert_eq!(read(&p.guest().join("b.txt")), "edited on the Mac");
    assert_eq!(read(&p.guest().join("src/a.rs")), "a");
}

#[test]
fn a_new_folder_with_the_projects_files_syncs_as_at_a_first_sync_and_another_is_told_apart() {
    let (p, mut engine, mut conn) = synced(&[
        ("src/a.rs", "a"),
        ("src/b.rs", "b"),
        ("c.txt", "c"),
        ("d.txt", "d"),
    ]);
    // Put back from an older copy (a backup, a share's snapshot): another inode,
    // one file older, one missing.
    let copy = p.host.with_file_name("copy");
    copy_tree(&p.host, &copy);
    fs::remove_dir_all(&p.host).unwrap();
    fs::rename(&copy, &p.host).unwrap();
    write(&p.host.join("c.txt"), "c, older");
    fs::remove_file(p.host.join("d.txt")).unwrap();
    Pair::settle(&mut engine, &mut conn);
    assert_eq!(engine.status().error, None);
    assert_eq!(
        read(&p.guest().join("d.txt")),
        "d",
        "nothing deleted in the machine"
    );
    assert_eq!(
        read(&p.host.join("d.txt")),
        "d",
        "what only the machine has comes back"
    );
    let versions: std::collections::BTreeSet<String> = fs::read_dir(p.guest())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("c.txt"))
        .map(|e| read(&e.path()))
        .collect();
    assert_eq!(
        versions,
        std::collections::BTreeSet::from(["c".to_owned(), "c, older".to_owned()]),
        "both versions kept: a conflict, not an overwrite"
    );
    assert_eq!(read(&p.guest().join("src/a.rs")), "a");

    // Another project at the path: nothing of the machine's goes.
    let away = p.host.with_file_name("away");
    fs::rename(&p.host, &away).unwrap();
    write(&p.host.join("README"), "another project");
    write(&p.host.join("lib/x.py"), "x");
    cycles(&mut engine, &mut conn, 3);
    assert_eq!(engine.status().error, Some(Stop::FolderReplaced));
    assert_eq!(read(&p.guest().join("src/b.rs")), "b");
    assert!(!p.guest().join("README").exists());
    assert!(engine.next_try().is_some(), "it looks again by itself");

    // The project's folder back.
    fs::remove_dir_all(&p.host).unwrap();
    fs::rename(&away, &p.host).unwrap();
    Pair::settle(&mut engine, &mut conn);
    assert_eq!(engine.status().error, None);
    assert_eq!(read(&p.guest().join("src/b.rs")), "b");
}

#[test]
fn another_folder_put_in_place_while_the_machine_was_off_is_not_the_project() {
    let (p, mut engine, conn) = synced(&[("src/a.rs", "a"), ("b.txt", "b")]);
    engine.finished(true);
    drop((engine, conn));
    fs::rename(&p.host, p.host.with_file_name("away")).unwrap();
    write(&p.host.join("other.txt"), "o");
    let mut engine = Engine::new(p.project.clone());
    let mut conn = p.conn();
    cycles(&mut engine, &mut conn, 2);
    assert_eq!(engine.status().error, Some(Stop::FolderReplaced));
    assert_eq!(read(&p.guest().join("b.txt")), "b");
    assert!(!p.guest().join("other.txt").exists());
}

#[test]
fn a_folder_emptied_while_synced_waits_and_an_agent_may_fill_it_meanwhile() {
    let (p, mut engine, mut conn) = synced(&[("src/a.rs", "a"), ("b.txt", "b")]);
    fs::remove_dir_all(p.host.join("src")).unwrap();
    fs::remove_file(p.host.join("b.txt")).unwrap();
    cycles(&mut engine, &mut conn, 2);
    assert!(
        matches!(&engine.status().error, Some(Stop::MassDeletion(m)) if m.on_guest && m.files == 2),
        "{:?}",
        engine.status().error
    );
    assert_eq!(read(&p.guest().join("src/a.rs")), "a", "nothing deleted yet");
    assert!(engine.next_try().is_some(), "it looks again by itself");
    // An agent starts the project over in the machine: its files still sync.
    write(&p.guest().join("new/main.rs"), "fn main() {}");
    cycles(&mut engine, &mut conn, 2);
    assert_eq!(read(&p.host.join("new/main.rs")), "fn main() {}");
}

#[test]
fn most_of_the_project_deleted_in_the_machine_waits_before_the_mac_follows() {
    let files: Vec<(String, String)> = (0..30).map(|i| (format!("f{i}.txt"), format!("{i}"))).collect();
    let refs: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let (p, mut engine, mut conn) = synced(&refs);
    // An agent removes the project to clone it again; the clone is not there yet.
    for (name, _) in &files[..25] {
        fs::remove_file(p.guest().join(name)).unwrap();
    }
    cycles(&mut engine, &mut conn, 2);
    assert!(
        matches!(&engine.status().error, Some(Stop::MassDeletion(m)) if !m.on_guest && m.files == 25),
        "{:?}",
        engine.status().error
    );
    assert_eq!(
        read(&p.host.join("f0.txt")),
        "0",
        "nothing moved to the recovery folder"
    );
    // The clone brings them back: nothing was ever deleted on the Mac.
    for (name, text) in &files[..25] {
        write(&p.guest().join(name), text);
    }
    Pair::settle(&mut engine, &mut conn);
    assert_eq!(engine.status().error, None);
    assert!(!p.project.recovery_dir().exists());
}

#[test]
fn a_project_folder_made_anew_in_the_machine_keeps_syncing() {
    let (p, mut engine, mut conn) = synced(&[("a.txt", "a")]);
    // An agent clones the project again in place.
    let g = p.guest();
    fs::rename(&g, g.with_file_name("proj-old")).unwrap();
    fs::create_dir(&g).unwrap();
    write(&g.join("a.txt"), "a");
    write(&g.join("new.txt"), "from the new clone");
    cycles(&mut engine, &mut conn, 3);
    assert_eq!(engine.status().error, None);
    assert_eq!(read(&p.host.join("new.txt")), "from the new clone");
    // And what it does there next.
    write(&g.join("later.txt"), "later");
    let only = std::collections::BTreeSet::from(["later.txt".to_owned()]);
    engine
        .cycle(&mut conn, 0, Changes::Nothing, Changes::Paths(only))
        .unwrap();
    assert_eq!(read(&p.host.join("later.txt")), "later");
}

#[test]
fn restoring_the_guest_still_checks_the_host_folder_before_syncing() {
    let (mut p, mut engine, conn) = synced(&[("original", "keep")]);
    engine.finished(true);
    drop((engine, conn));
    let real = p.host.with_file_name("original-folder");
    fs::rename(&p.host, &real).unwrap();
    write(&p.host.join("unrelated"), "other project");
    p.project.binding = anclav_domain::Project::binding_after_restore(&p.project.binding, 1);
    let mut engine = Engine::new(p.project.clone());
    let mut conn = p.conn();
    cycles(&mut engine, &mut conn, 2);
    assert_eq!(engine.status().error, Some(Stop::FolderReplaced));
    assert!(!p.guest().join("unrelated").exists());
    assert!(!p.host.join("original").exists());
}

#[test]
fn restoring_an_older_guest_disk_does_not_roll_back_the_host() {
    let p = Pair::new();
    let mut engine = Engine::new(p.project.clone());
    let mut conn = p.conn();
    write(&p.host.join("notes.txt"), "snapshot");
    touch(&p.host.join("notes.txt"), 1_600_000_000);
    Pair::settle(&mut engine, &mut conn);
    let old = read(&p.guest().join("notes.txt"));

    write(&p.host.join("notes.txt"), "current");
    touch(&p.host.join("notes.txt"), 1_700_000_000);
    write(&p.host.join("new.txt"), "after snapshot");
    Pair::settle(&mut engine, &mut conn);
    assert_eq!(read(&p.guest().join("new.txt")), "after snapshot");
    assert_eq!(read(&p.guest().join("notes.txt")), "current");
    engine.save();
    drop(conn);
    drop(engine);

    // Restore only the guest disk, then start a new sync session.
    write(&p.guest().join("notes.txt"), &old);
    touch(&p.guest().join("notes.txt"), 1_600_000_000);
    fs::remove_file(p.guest().join("new.txt")).unwrap();
    let mut project = p.project.clone();
    project.binding = anclav_domain::Project::binding_after_restore(&project.binding, 1);
    let mut restarted = Engine::new(project.clone());
    let mut conn = p.conn();
    Pair::settle(&mut restarted, &mut conn);
    assert_eq!(read(&p.guest().join("new.txt")), "after snapshot");
    let copy = "notes.txt.conflict-guest-20261208-153012";
    assert_eq!(read(&p.host.join(copy)), "snapshot");
    assert_eq!(read(&p.host.join("notes.txt")), "current");
    assert_eq!(read(&p.host.join("new.txt")), "after snapshot");

    // A normal restart must use the new base. A real guest deletion now propagates.
    restarted.finished(true);
    drop((restarted, conn));
    fs::remove_file(p.guest().join("new.txt")).unwrap();
    let mut next = Engine::new(project);
    Pair::settle(&mut next, &mut p.conn());
    assert!(!p.host.join("new.txt").exists());
}

#[test]
fn a_restored_file_with_a_future_timestamp_does_not_replace_the_host_version() {
    let (mut p, mut engine, conn) = synced(&[("notes", "current")]);
    engine.finished(true);
    drop((engine, conn));
    write(&p.guest().join("notes"), "snapshot");
    touch(&p.guest().join("notes"), 2_100_000_000);
    p.project.binding = anclav_domain::Project::binding_after_restore(&p.project.binding, 1);
    let mut restarted = Engine::new(p.project.clone());
    let mut conn = p.conn();
    Pair::settle(&mut restarted, &mut conn);
    assert_eq!(read(&p.host.join("notes")), "current");
    assert_eq!(
        read(&p.host.join("notes.conflict-guest-20261208-153012")),
        "snapshot"
    );

    // Subsequent conflicts use the usual timestamp rule.
    write(&p.host.join("notes"), "host edit");
    touch(&p.host.join("notes"), 1_700_000_000);
    write(&p.guest().join("notes"), "guest edit");
    touch(&p.guest().join("notes"), 1_800_000_000);
    Pair::settle(&mut restarted, &mut conn);
    assert_eq!(read(&p.host.join("notes")), "guest edit");
    assert_eq!(
        read(&p.host.join("notes.conflict-host-20261208-153012")),
        "host edit"
    );
}

#[test]
fn restore_survives_missing_or_corrupt_state_and_blocked_restarts() {
    for corrupt in [true, false] {
        let (mut p, mut engine, conn) = synced(&[("notes", "current")]);
        engine.finished(true);
        drop((engine, conn));
        if corrupt {
            fs::write(&p.project.state_file, "{").unwrap();
        } else {
            fs::remove_file(&p.project.state_file).unwrap();
        }
        write(&p.guest().join("notes"), "snapshot");
        write(&p.guest().join("guest-only"), "keep");
        touch(&p.guest().join("notes"), 2_100_000_000);
        p.project.binding = anclav_domain::Project::binding_after_restore(&p.project.binding, 1);
        for space in [false, true] {
            let mut blocked = p.project.clone();
            if space {
                blocked.limits.min_free = u64::MAX;
            } else {
                blocked.limits.max_total = 1;
            }
            let mut engine = Engine::new(blocked);
            let mut conn = p.conn();
            cycles(&mut engine, &mut conn, 2);
            engine.reconnected();
            cycles(&mut engine, &mut conn, 1);
            engine.finished(false);
            assert_eq!(read(&p.host.join("notes")), "current");
        }
        Pair::settle(&mut Engine::new(p.project.clone()), &mut p.conn());
        assert_eq!(read(&p.host.join("notes")), "current");
        assert_eq!(read(&p.host.join("guest-only")), "keep");
    }
}

#[test]
fn restored_directory_cannot_displace_a_host_file() {
    let (mut p, mut engine, conn) = synced(&[("notes", "current")]);
    engine.finished(true);
    drop((engine, conn));
    fs::remove_file(p.guest().join("notes")).unwrap();
    write(&p.guest().join("notes/child"), "snapshot");
    p.project.binding = anclav_domain::Project::binding_after_restore(&p.project.binding, 1);
    let mut engine = Engine::new(p.project.clone());
    cycles(&mut engine, &mut p.conn(), 2);
    assert!(matches!(engine.status().error, Some(Stop::BothChanged { .. })));
    assert_eq!(read(&p.host.join("notes")), "current");
    assert_eq!(read(&p.guest().join("notes/child")), "snapshot");
}

#[test]
fn interrupted_restore_retries_unreadable_files_after_the_folder_returns() {
    use std::os::unix::fs::PermissionsExt;
    let (mut p, mut engine, conn) = synced(&[("a", "old"), ("b", "old")]);
    engine.finished(true);
    drop((engine, conn));
    for name in ["a", "b"] {
        write(&p.host.join(name), "current");
        touch(&p.guest().join(name), 2_100_000_000);
    }
    let blocked = p.host.join("b");
    fs::set_permissions(&blocked, fs::Permissions::from_mode(0o0)).unwrap();
    if fs::File::open(&blocked).is_ok() {
        return;
    }
    p.project.binding = anclav_domain::Project::binding_after_restore(&p.project.binding, 1);
    let mut engine = Engine::new(p.project.clone());
    Pair::settle(&mut engine, &mut p.conn());
    assert_eq!(read(&p.guest().join("a")), "current");
    assert_eq!(read(&p.guest().join("b")), "old");
    engine.finished(false);
    drop(engine);
    let away = p.host.with_file_name("away");
    fs::rename(&p.host, &away).unwrap();
    let mut engine = Engine::new(p.project.clone());
    cycles(&mut engine, &mut p.conn(), 1);
    assert_eq!(engine.status().error, Some(Stop::FolderGone));
    fs::rename(away, &p.host).unwrap();
    fs::set_permissions(&blocked, fs::Permissions::from_mode(0o600)).unwrap();
    Pair::settle(&mut engine, &mut p.conn());
    assert_eq!(read(&blocked), "current");
    assert_eq!(read(&p.guest().join("b")), "current");
}
