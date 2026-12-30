//! What is at a project's path when it is not the folder the sync read: on the
//! Mac a share mounted again, a folder put back or another one in its place; in
//! the machine a folder an agent made anew.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use std::fs;
use std::path::Path;

use anclav_sync::{Changes, Engine, Stop};

mod common;
use common::{Pair, read, write};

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
fn python_discovery_can_miss_an_unreadable_test_even_with_a_passing_test_present() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let p = Pair::new();
    write(&p.host.join("test_ok.py"), "assert True");
    let hidden = p.host.join("test_fail.py");
    write(&hidden, "assert False");
    symlink("/outside", p.host.join("outside")).unwrap();
    fs::set_permissions(&hidden, fs::Permissions::from_mode(0)).unwrap();
    if fs::File::open(&hidden).is_ok() {
        return;
    }
    let mut engine = Engine::new(p.project.clone());
    Pair::settle(&mut engine, &mut p.conn());
    assert!(p.guest().join("test_ok.py").exists());
    assert!(!p.guest().join("test_fail.py").exists());
    assert_eq!(engine.status().skipped, 2);
    assert_eq!(engine.status().external_links, 1);
}
