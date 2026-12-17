#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use super::*;
use crate::runner_place::Place;

#[test]
fn a_living_place_is_kept_and_a_crashed_ones_folder_and_record_go() {
    let tmp = tempfile::tempdir().unwrap();
    let records = tmp.path().join("anclav").join(PLACE_RECORDS);
    let base = tmp.path().join("tmp");

    let alive = Place::new(&base, Some(&records)).unwrap();
    // A place whose process crashed: its record is not held any more.
    let crashed = Place::new(&base, Some(&records)).unwrap();
    let crashed_root = crashed.root().to_path_buf();
    let crashed_record = records.join(format!(
        "{}.lock",
        crashed_root.file_name().unwrap().to_string_lossy()
    ));
    // A crash: neither the folder nor the record is removed, and the lock goes.
    std::mem::forget(crashed);
    release_for_test(&crashed_record);

    assert_eq!(sweep_stale_places(&records, &base), 1);
    assert!(!crashed_root.exists(), "the crashed place's folder went");
    assert!(!crashed_record.exists(), "and its record");
    assert!(alive.root().exists(), "a living place stays");
    assert_eq!(sweep_stale_places(&records, &base), 0);
}

#[test]
fn a_record_naming_anything_but_a_place_of_ours_removes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let records = tmp.path().join(PLACE_RECORDS);
    fs::create_dir_all(&records).unwrap();
    let base = fs::canonicalize(tmp.path()).unwrap().join("tmp");
    fs::create_dir_all(&base).unwrap();
    // A 32-hex folder of this user, but not directly in the scratch base.
    let deeper = base.join("x/0123456789abcdef0123456789abcdee");
    fs::create_dir_all(&deeper).unwrap();
    let mine = tmp.path().join("keep-me");
    fs::create_dir_all(&mine).unwrap();
    let hex_link = tmp.path().join("0123456789abcdef0123456789abcdef");
    std::os::unix::fs::symlink(&mine, &hex_link).unwrap();
    for (name, target) in [
        ("a", mine.clone()),
        ("b", hex_link.clone()),
        ("c", PathBuf::from("relative")),
        ("d", deeper.clone()),
    ] {
        fs::write(
            records.join(format!("{name}.lock")),
            target.as_os_str().as_encoded_bytes(),
        )
        .unwrap();
    }
    assert_eq!(sweep_stale_places(&records, &base), 0);
    assert!(mine.exists() && hex_link.exists() && deeper.exists());
}

/// Stands in for the kernel letting go of a crashed process's lock: the record
/// is rewritten as a fresh, unlocked file with the same content.
fn release_for_test(record: &Path) {
    let text = fs::read(record).unwrap();
    fs::remove_file(record).unwrap();
    fs::write(record, text).unwrap();
}

#[test]
fn only_processes_working_inside_the_folder_are_named() {
    let text =
        "p10\nfcwd\nn/private/tmp/abc/w/build-1\np11\nfcwd\nn/private/tmp/abcd\np12\nfcwd\nn/Users/alice\n";
    assert_eq!(in_folder(text, Path::new("/private/tmp/abc")), vec![10]);
}

#[test]
fn only_the_noted_groups_processes_started_since_the_place_was_made_are_named() {
    let ps = "  10   10 00:03\n  11   10 00:02\n  12   20 00:01\n  13   10 3-00:00:00\n";
    assert_eq!(
        in_groups(ps, &[10], std::time::Duration::from_secs(60)),
        vec![10, 11]
    );
    assert!(in_groups(ps, &[30], std::time::Duration::from_secs(60)).is_empty());
}

#[test]
fn a_record_has_its_name_only_once_written_and_held() {
    let tmp = tempfile::tempdir().unwrap();
    let records = tmp.path().join(PLACE_RECORDS);
    let root = tmp.path().join("0123456789abcdef0123456789abcdef");
    fs::create_dir_all(&root).unwrap();
    let held = Record::hold(&records, &root).unwrap();
    let names: Vec<_> = fs::read_dir(&records)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["0123456789abcdef0123456789abcdef.lock".to_owned()]);
    assert_eq!(
        fs::read_to_string(records.join(&names[0])).unwrap(),
        root.display().to_string()
    );
    drop(held);
    assert!(fs::read_dir(&records).unwrap().next().is_none());
}
