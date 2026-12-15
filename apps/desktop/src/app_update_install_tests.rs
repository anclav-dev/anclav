//! Unit tests for `app_update_install.rs`.

use super::*;

#[test]
fn installable_bundle_detection_accepts_writable_app_and_rejects_dev_bin() {
    let tmp = tempfile::tempdir().unwrap();
    let exe = tmp.path().join("anclav.app/Contents/MacOS/anclav-desktop");
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    assert_eq!(
        installable_app_bundle_for(&exe),
        Some(tmp.path().join("anclav.app"))
    );
    let dev_bin = tmp.path().join("target/release/anclav-desktop");
    assert_eq!(installable_app_bundle_for(&dev_bin), None);
}

#[test]
fn prune_staged_siblings_removes_older_versions_only() {
    let tmp = tempfile::tempdir().unwrap();
    let staged = tmp.path().join("staged");
    let old_v = staged.join("0.2.0");
    let current_v = staged.join("0.2.2");
    let leftover_file = staged.join("partial.tmp");
    fs::create_dir_all(&old_v).unwrap();
    fs::write(old_v.join("anclav.AppImage"), b"old").unwrap();
    fs::create_dir_all(&current_v).unwrap();
    fs::write(current_v.join("marker"), b"new").unwrap();
    fs::write(&leftover_file, b"tmp").unwrap();

    prune_staged_siblings(&current_v);

    assert!(!old_v.exists(), "stale version dir must be pruned");
    assert!(!leftover_file.exists(), "stale file must be pruned");
    assert!(current_v.join("marker").exists(), "target stage_dir must remain");
}

#[test]
fn relaunch_scripts_unset_appimage_env_and_cleanup_staged_dir() {
    for var in [
        "APPDIR",
        "APPIMAGE",
        "ARGV0",
        "OWD",
        "LD_LIBRARY_PATH",
        "XDG_DATA_DIRS",
        "GSETTINGS_SCHEMA_DIR",
        "WEBKIT_EXEC_PATH",
        "GIO_MODULE_DIR",
        "GST_PLUGIN_SYSTEM_PATH",
    ] {
        assert!(
            LINUX_RELAUNCH_SCRIPT.contains(var),
            "Linux relaunch script must unset {var}"
        );
    }
    assert!(LINUX_RELAUNCH_SCRIPT.contains("unset APPDIR"));
    assert!(LINUX_RELAUNCH_SCRIPT.contains("rm -rf \"$staged_dir\""));
    assert!(MACOS_RELAUNCH_SCRIPT.contains("rm -rf \"$staged_dir\""));
}
