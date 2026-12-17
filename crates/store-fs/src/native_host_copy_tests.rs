use std::fs;
use std::os::unix::fs::{MetadataExt, symlink};

use serde_json::Value;

use super::*;
use crate::native_host::firefox_addon_id;

const SHIPPED_ID: &str = "transfer@anclav.dev";
const KEY: &str = "abc";

fn firefox_manifest(id: &str) -> String {
    format!(
        r#"{{"manifest_version":3,"version":"0.2.0","name":"x","browser_specific_settings":{{"gecko":{{"id":"{id}","strict_min_version":"109.0"}}}}}}"#
    )
}

/// A shipped extension: Chrome's manifest at the top, the Firefox ones, and
/// a checkout's tests (never part of the copy).
fn shipped(root: &Path) -> PathBuf {
    let src = root.join("session-transfer");
    fs::create_dir_all(src.join("firefox/_locales/en")).unwrap();
    fs::create_dir_all(src.join("icons")).unwrap();
    fs::create_dir_all(src.join("test")).unwrap();
    fs::write(
        src.join("manifest.json"),
        format!(r#"{{"manifest_version":3,"version":"0.2.0","key":"{KEY}"}}"#),
    )
    .unwrap();
    fs::write(src.join("manifest.firefox.json"), firefox_manifest(SHIPPED_ID)).unwrap();
    fs::write(src.join("firefox/manifest.json"), firefox_manifest(SHIPPED_ID)).unwrap();
    fs::write(src.join("firefox/background.js"), "// bg\n").unwrap();
    fs::write(src.join("background.js"), "// bg\n").unwrap();
    fs::write(src.join("firefox/_locales/en/messages.json"), "{}").unwrap();
    fs::write(src.join("icons/icon-16.png"), [0u8; 4]).unwrap();
    fs::write(src.join("test/helpers.test.mjs"), "// test\n").unwrap();
    src
}

fn json(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

fn gecko_id(path: &Path) -> String {
    json(path)["browser_specific_settings"]["gecko"]["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn setup() -> (tempfile::TempDir, PathBuf, PathBuf, String) {
    let tmp = tempfile::tempdir().unwrap();
    let src = shipped(tmp.path());
    let data = tmp.path().join("data");
    let id = firefox_addon_id(&data).unwrap();
    (tmp, src, data, id)
}

#[test]
fn the_copy_carries_this_computers_id_and_one_version_and_keeps_chromes_key() {
    let (_tmp, src, data, id) = setup();
    let copy = sync_extension_copy(&src, &data, &id).unwrap();
    assert_eq!(copy.dir, data.join(EXTENSION_COPY_DIR));
    assert!(copy.changed);
    assert_eq!(gecko_id(&copy.dir.join("firefox/manifest.json")), id);
    assert_eq!(gecko_id(&copy.dir.join("manifest.firefox.json")), id);
    let chrome = json(&copy.dir.join("manifest.json"));
    assert_eq!(chrome["key"], KEY, "Chrome's key, so its id, stays as shipped");
    assert!(copy.version.starts_with("0.2.0."), "{}", copy.version);
    for m in ["manifest.json", "firefox/manifest.json", "manifest.firefox.json"] {
        assert_eq!(json(&copy.dir.join(m))["version"], copy.version.as_str(), "{m}");
    }
    assert_eq!(
        extension_copy_version(&data).as_deref(),
        Some(copy.version.as_str())
    );
    assert_eq!(fs::read(copy.dir.join("icons/icon-16.png")).unwrap(), [0u8; 4]);
    assert!(copy.dir.join("firefox/_locales/en/messages.json").is_file());
    assert!(!copy.dir.join("test").exists(), "a checkout's tests stay out");
    assert_eq!(
        gecko_id(&src.join("firefox/manifest.json")),
        SHIPPED_ID,
        "source untouched"
    );
}

#[test]
fn an_update_keeps_the_folder_and_unchanged_files_where_the_browser_loaded_them() {
    let (_tmp, src, data, id) = setup();
    let first = sync_extension_copy(&src, &data, &id).unwrap();
    let folder = fs::metadata(&first.dir).unwrap().ino();
    let icon = fs::metadata(first.dir.join("icons/icon-16.png")).unwrap().ino();

    let again = sync_extension_copy(&src, &data, &id).unwrap();
    assert!(!again.changed, "nothing to do");
    assert_eq!(again.version, first.version);

    fs::write(src.join("background.js"), "// bg 2\n").unwrap();
    fs::write(first.dir.join("stale.js"), "old").unwrap();
    fs::create_dir_all(first.dir.join("old-folder")).unwrap();
    let updated = sync_extension_copy(&src, &data, &id).unwrap();
    assert!(updated.changed);
    assert_ne!(updated.version, first.version, "new files, new version");
    assert_eq!(fs::metadata(&updated.dir).unwrap().ino(), folder, "same folder");
    assert_eq!(
        fs::metadata(updated.dir.join("icons/icon-16.png")).unwrap().ino(),
        icon,
        "an unchanged file is not rewritten"
    );
    assert_eq!(
        fs::read_to_string(updated.dir.join("background.js")).unwrap(),
        "// bg 2\n"
    );
    assert!(!updated.dir.join("stale.js").exists());
    assert!(!updated.dir.join("old-folder").exists());
    let leftovers: Vec<_> = fs::read_dir(&data)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(leftovers.len(), 2, "the id file and the copy only: {leftovers:?}");
}

#[test]
fn a_copy_made_whole_by_an_older_app_is_updated_in_place() {
    let (_tmp, src, data, id) = setup();
    let dir = data.join(EXTENSION_COPY_DIR);
    fs::create_dir_all(dir.join("firefox")).unwrap();
    fs::write(dir.join("manifest.json"), r#"{"version":"0.1.0"}"#).unwrap();
    let folder = fs::metadata(&dir).unwrap().ino();
    let copy = sync_extension_copy(&src, &data, &id).unwrap();
    assert_eq!(fs::metadata(&copy.dir).unwrap().ino(), folder);
    assert_eq!(
        extension_copy_version(&data).as_deref(),
        Some(copy.version.as_str())
    );
}

#[test]
fn a_link_in_the_source_or_in_place_of_the_copy_is_refused() {
    let (tmp, src, data, id) = setup();
    symlink("/etc/hosts", src.join("firefox/hosts.js")).unwrap();
    assert!(sync_extension_copy(&src, &data, &id).is_err());
    assert!(!data.join(EXTENSION_COPY_DIR).exists());
    fs::remove_file(src.join("firefox/hosts.js")).unwrap();
    symlink(tmp.path(), data.join(EXTENSION_COPY_DIR)).unwrap();
    assert!(sync_extension_copy(&src, &data, &id).is_err());
    assert!(sync_extension_copy(&src, &data, "*").is_err());
}

#[test]
fn a_link_inside_the_copy_is_replaced_never_followed() {
    let (tmp, src, data, id) = setup();
    let outside = tmp.path().join("outside.js");
    fs::write(&outside, "mine").unwrap();
    let copy = sync_extension_copy(&src, &data, &id).unwrap();
    fs::remove_file(copy.dir.join("background.js")).unwrap();
    symlink(&outside, copy.dir.join("background.js")).unwrap();
    symlink(&outside, copy.dir.join("extra.js")).unwrap();
    sync_extension_copy(&src, &data, &id).unwrap();
    assert_eq!(fs::read_to_string(&outside).unwrap(), "mine");
    assert!(
        fs::symlink_metadata(copy.dir.join("background.js"))
            .unwrap()
            .is_file()
    );
    assert!(fs::symlink_metadata(copy.dir.join("extra.js")).is_err());
}

#[test]
fn copies_made_at_once_all_succeed() {
    let (_tmp, src, data, id) = setup();
    std::thread::scope(|s| {
        let all: Vec<_> = (0..4)
            .map(|_| s.spawn(|| sync_extension_copy(&src, &data, &id)))
            .collect();
        for t in all {
            t.join().unwrap().unwrap();
        }
    });
    assert_eq!(
        gecko_id(&data.join(EXTENSION_COPY_DIR).join("manifest.firefox.json")),
        id
    );
}

#[test]
fn the_version_has_the_shipped_parts_and_a_number_chrome_accepts() {
    let entries = |version: &str| {
        vec![(
            PathBuf::from("manifest.json"),
            format!(r#"{{"version":"{version}"}}"#).into_bytes(),
        )]
    };
    for (shipped, start) in [
        ("1.2.3", "1.2.3."),
        ("4", "4.0.0."),
        ("x", "0.0.0."),
        ("1.2.3.4", "1.2.3."),
    ] {
        let v = copy_version(&entries(shipped));
        assert!(v.starts_with(start), "{shipped} -> {v}");
        let parts: Vec<&str> = v.split('.').collect();
        assert_eq!(parts.len(), 4, "{v}");
        for p in parts {
            let n: u32 = p.parse().unwrap();
            assert!(n <= 65_535 && (n == 0 || !p.starts_with('0')), "{v}");
        }
    }
    assert_eq!(copy_version(&entries("1.2.3")), copy_version(&entries("1.2.3")));
    assert!(extension_copy_version(Path::new("/nonexistent")).is_none());
}
