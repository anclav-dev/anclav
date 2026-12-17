#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use super::*;

#[test]
fn a_place_is_a_random_private_folder_of_tmp_recorded_and_forgotten_whole() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let id = ProfileId::try_from("work-mail").unwrap();
    fs::create_dir_all(layout.profile(&id)).unwrap();
    let first = fresh(&layout, &id).unwrap();
    let name = first.file_name().unwrap().to_string_lossy().into_owned();
    assert!(is_ours(&first), "{name}");
    assert!(!name.contains("work") && !name.contains("mail"));
    let meta = fs::symlink_metadata(&first).unwrap();
    assert_eq!(meta.mode() & 0o777, PRIVATE_DIR);
    // Made, not mounted: no mount is reported.
    assert_eq!(recorded(&layout, &id), None);
    forget(&layout, &id).unwrap();
    assert!(!first.exists());
    assert!(!record(&layout, &id).exists());
    forget(&layout, &id).unwrap();
    let second = fresh(&layout, &id).unwrap();
    assert_ne!(first, second);
    forget(&layout, &id).unwrap();
}

#[test]
fn a_record_naming_anything_else_is_never_used_nor_removed() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let id = ProfileId::try_from("p").unwrap();
    fs::create_dir_all(layout.profile(&id)).unwrap();
    let elsewhere = dir.path().join("0123456789abcdef0123456789abcdef");
    fs::create_dir_all(&elsewhere).unwrap();
    for named in [
        elsewhere.to_string_lossy().into_owned(),
        "/private/tmp/../tmp/x".to_owned(),
        "/private/tmp/0123456789ABCDEF0123456789ABCDEF".to_owned(),
        "/".to_owned(),
    ] {
        fs::write(record(&layout, &id), &named).unwrap();
        assert_eq!(recorded(&layout, &id), None, "{named}");
        assert!(!is_ours(Path::new(&named)), "{named}");
    }
    fs::write(record(&layout, &id), elsewhere.to_string_lossy().as_bytes()).unwrap();
    forget(&layout, &id).unwrap();
    assert!(elsewhere.exists(), "only a place of ours is removed");
}
