use std::cell::Cell;
use std::fs;
use std::path::Path;

use anclav_store_fs::Layout;
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::{UninstallArgs, find_in, remove, run_in};
use crate::ctx::Ctx;

fn dir_entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn refusing_shared_folder_never_opens_ctx_or_mutates_directory() {
    let root = tempfile::tempdir().unwrap();
    let user_home = root.path().join("user");
    let data = root.path().join("shared-data");
    fs::create_dir_all(&user_home).unwrap();
    fs::create_dir_all(&data).unwrap();
    fs::write(data.join(".backup-exclusions"), "").unwrap();
    fs::write(data.join("keep.txt"), "personal").unwrap();

    let args = UninstallArgs {
        yes: true,
        with_store_items: false,
        shared_folder: false,
    };
    let opened = Cell::new(false);
    let err = run_in(
        Layout::new(&data),
        &user_home,
        &args,
        || Ok(true),
        |layout| {
            opened.set(true);
            Ctx::new_readonly(layout)
        },
    )
    .unwrap_err()
    .to_string();
    assert!(!opened.get(), "Ctx must never be opened when --shared-folder refusal applies");
    assert!(err.contains("--shared-folder"), "{err}");
    assert_eq!(dir_entries(&data), vec![".backup-exclusions", "keep.txt"]);
    assert_eq!(fs::read_to_string(data.join("keep.txt")).unwrap(), "personal");
}

#[test]
fn cancelling_uninstall_leaves_empty_and_existing_data_dirs_unmutated() {
    let root = tempfile::tempdir().unwrap();
    let user_home = root.path().join("user");
    fs::create_dir_all(&user_home).unwrap();

    // Empty data directory stays empty.
    let empty = root.path().join("empty-home");
    fs::create_dir_all(&empty).unwrap();
    let args = UninstallArgs {
        yes: false,
        with_store_items: false,
        shared_folder: false,
    };
    run_in(Layout::new(&empty), &user_home, &args, || Ok(false), Ctx::new_readonly).unwrap();
    assert!(dir_entries(&empty).is_empty());

    // Existing data directory without vault-scope or server-owner is never mutated on cancel.
    let existing = root.path().join("existing-home");
    fs::create_dir_all(&existing).unwrap();
    fs::write(existing.join(".backup-exclusions"), "").unwrap();
    fs::write(existing.join("settings.json"), "{}").unwrap();
    let before = dir_entries(&existing);
    run_in(
        Layout::new(&existing),
        &user_home,
        &args,
        || Ok(false),
        Ctx::new_readonly,
    )
    .unwrap();
    assert_eq!(
        dir_entries(&existing),
        before,
        "cancelling uninstall must leave existing data directory completely unmutated"
    );
}

#[test]
fn confirmed_uninstall_removes_all_anclav_files_including_teardown_locks_and_home_dir() {
    let root = tempfile::tempdir().unwrap();
    let user_home = root.path().join("user");
    let data = root.path().join("anclav-home");
    fs::create_dir_all(&user_home).unwrap();
    fs::create_dir_all(&data).unwrap();
    fs::write(data.join(".backup-exclusions"), "").unwrap();
    fs::write(data.join("settings.json"), "{}").unwrap();

    // Seed a profile so `find_in` inspects real Anclav data.
    let seed_ctx = Ctx::for_tests(&data);
    let mut rng = StdRng::seed_from_u64(61);
    let profile = seed_ctx.profile_service().create("TearDown", &mut rng).unwrap();
    // Remove the synthetic `anclav` test binary written by `Ctx::for_tests` (not an Anclav data file).
    let _ = fs::remove_file(data.join("anclav"));

    let found = find_in(Layout::new(&data), &user_home, false, Ctx::new_readonly).unwrap();
    assert!(!found.footprint.data.is_empty());

    // Simulate lock & run files created during teardown (after `find_in`, before `remove` deletes data).
    let locks_dir = data.join("locks");
    fs::create_dir_all(&locks_dir).unwrap();
    fs::write(locks_dir.join(format!("{}.lock", profile.id.as_str())), "").unwrap();
    let run_dir = found.layout.run(&profile.id);
    fs::create_dir_all(&run_dir).unwrap();
    fs::write(run_dir.join("vmm.lock"), "").unwrap();

    remove(&found, false).unwrap();
    assert!(
        !data.exists(),
        "confirmed uninstall must remove teardown files and cleanly remove ANCLAV_HOME"
    );
}

#[test]
fn confirmed_shared_folder_uninstall_removes_anclav_entries_and_keeps_user_files() {
    let root = tempfile::tempdir().unwrap();
    let user_home = root.path().join("user");
    let data = root.path().join("shared-home");
    fs::create_dir_all(&user_home).unwrap();
    fs::create_dir_all(&data).unwrap();
    fs::write(data.join(".backup-exclusions"), "").unwrap();
    fs::write(data.join("settings.json"), "{}").unwrap();
    fs::write(data.join("notes.txt"), "keep me").unwrap();

    let args = UninstallArgs {
        yes: true,
        with_store_items: false,
        shared_folder: true,
    };
    run_in(Layout::new(&data), &user_home, &args, || Ok(true), Ctx::new_readonly).unwrap();
    assert!(data.exists());
    assert_eq!(dir_entries(&data), vec!["notes.txt"]);
    assert_eq!(fs::read_to_string(data.join("notes.txt")).unwrap(), "keep me");
}
