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
        "WEBKIT_INJECTED_BUNDLE_PATH",
        "GIO_MODULE_DIR",
        "GDK_PIXBUF_MODULE_FILE",
        "GDK_PIXBUF_MODULEDIR",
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

/// Runs `script` as the updater does: for the app process `pid`, waiting at
/// most `ticks` tenths of a second for it to end.
fn run_script(script: &str, pid: u32, target: &Path, next: &Path, staged: &Path, ticks: u32) {
    let status = Command::new("/bin/sh")
        .args(["-c", script, "--"])
        .arg(pid.to_string())
        .arg(target)
        .arg(next)
        .arg(staged)
        .arg(ticks.to_string())
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn an_app_that_outlives_the_wait_is_neither_replaced_nor_started_twice() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = Command::new("/bin/sleep").arg("30").spawn().unwrap();
    for script in [MACOS_RELAUNCH_SCRIPT, LINUX_RELAUNCH_SCRIPT] {
        let (target, next, staged) = (
            tmp.path().join("anclav"),
            tmp.path().join("next"),
            tmp.path().join("staged"),
        );
        fs::write(&target, "old").unwrap();
        fs::write(&next, "new").unwrap();
        fs::create_dir_all(&staged).unwrap();
        run_script(script, app.id(), &target, &next, &staged, 3);
        assert_eq!(fs::read_to_string(&target).unwrap(), "old", "not swapped");
        assert!(!next.exists(), "the copy next to it is cleaned");
        assert!(!tmp.path().join("anclav.prev").exists());
        assert!(staged.exists());
    }
    let _ = app.kill();
    let _ = app.wait();
}

#[test]
fn once_the_app_is_gone_the_update_takes_its_place_and_starts() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = tempfile::tempdir().unwrap();
    let started = tmp.path().join("started");
    let target = tmp.path().join("anclav.AppImage");
    let next = tmp.path().join("next");
    let staged = tmp.path().join("staged");
    // The new program says it started by renaming a written file into place, so
    // the moment `started` exists it holds all it says.
    let new = format!(
        "#!/bin/sh\necho new > '{0}.part' && mv '{0}.part' '{0}'\n",
        started.display()
    );
    for (path, text) in [(&target, "#!/bin/sh\n"), (&next, new.as_str())] {
        fs::write(path, text).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    fs::create_dir_all(&staged).unwrap();
    let mut gone = Command::new("/bin/sh").args(["-c", "exit 0"]).spawn().unwrap();
    gone.wait().unwrap();
    run_script(
        LINUX_RELAUNCH_SCRIPT,
        gone.id(),
        &target,
        &next,
        &staged,
        RELAUNCH_WAIT_TICKS,
    );
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !started.exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(fs::read_to_string(&started).unwrap(), "new\n");
    assert_eq!(fs::read_to_string(&target).unwrap(), new);
    assert!(!next.exists() && !staged.exists());
}
