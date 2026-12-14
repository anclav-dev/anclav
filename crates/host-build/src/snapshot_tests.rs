//! Unit tests for symlink, hardlink, special file, and snapshot workspace safety.

use super::*;
use std::fs::Permissions;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::net::UnixListener;
use tempfile::TempDir;

#[test]
fn rejects_absolute_and_parent_escaping_symlinks() {
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("proj");
    let scratch = tmp.path().join("scratch");
    fs::create_dir_all(project.join("src")).unwrap();

    symlink("/etc/hosts", project.join("src/leak")).unwrap();
    let err = create_snapshot(&project, &scratch, "proj").unwrap_err();
    assert!(matches!(err, HostBuildError::SymlinkEscape { .. }));

    fs::remove_file(project.join("src/leak")).unwrap();
    symlink("../../../secret", project.join("src/rel_leak")).unwrap();
    let err = create_snapshot(&project, &scratch, "proj").unwrap_err();
    assert!(matches!(err, HostBuildError::SymlinkEscape { .. }));
}

#[test]
fn rejects_hardlinks_and_special_files() {
    let tmp = TempDir::new().unwrap();
    let outside = tmp.path().join("outside-secret");
    fs::write(&outside, "secret").unwrap();

    let project = tmp.path().join("proj");
    let scratch = tmp.path().join("scratch");
    fs::create_dir_all(&project).unwrap();
    fs::hard_link(&outside, project.join("hardlinked.txt")).unwrap();

    let err = create_snapshot(&project, &scratch, "proj").unwrap_err();
    assert!(matches!(err, HostBuildError::HardlinkRejected { nlink: 2, .. }));

    fs::remove_file(project.join("hardlinked.txt")).unwrap();
    let sock_path = project.join("evil.sock");
    let _listener = UnixListener::bind(&sock_path).unwrap();
    let err = create_snapshot(&project, &scratch, "proj").unwrap_err();
    assert!(matches!(err, HostBuildError::SpecialFileRejected { .. }));
}

#[test]
fn project_named_home_or_tmp_never_collides_and_mode_is_0700() {
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("home");
    let scratch = tmp.path().join("scratch");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("a.txt"), "ok").unwrap();

    for tricky in ["home", "tmp", "profile.sb"] {
        let snap = create_snapshot(&project, &scratch, tricky).unwrap();
        assert_eq!(
            snap.work_root().metadata().unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_ne!(snap.snapshot_dir(), snap.scratch_home());
        assert_ne!(snap.snapshot_dir(), snap.scratch_tmp());
        assert_eq!(
            fs::read_to_string(snap.snapshot_dir().join("a.txt")).unwrap(),
            "ok"
        );
    }
}

#[test]
fn rejects_scratch_root_inside_project_dir_and_cleans_readonly_dirs() {
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("proj");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("f.txt"), "hi").unwrap();

    let nested_scratch = project.join("nested-scratch");
    let err = create_snapshot(&project, &nested_scratch, "proj").unwrap_err();
    assert!(matches!(err, HostBuildError::InvalidPath { .. }));

    let scratch = tmp.path().join("scratch");
    let snap = create_snapshot(&project, &scratch, "proj").unwrap();
    let work_root = snap.work_root().to_path_buf();
    let locked_dir = snap.snapshot_dir().join("locked");
    fs::create_dir(&locked_dir).unwrap();
    fs::write(locked_dir.join("inner.txt"), "x").unwrap();
    fs::set_permissions(&locked_dir, Permissions::from_mode(0o500)).unwrap();

    drop(snap);
    assert!(!work_root.exists(), "Drop must clean up read-only directories");
}

#[test]
fn snapshot_excludes_top_level_skipped_dirs_and_enforces_max_depth() {
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("proj");
    let scratch = tmp.path().join("scratch");
    fs::create_dir_all(project.join("src")).unwrap();
    fs::create_dir_all(project.join(".git/hooks")).unwrap();
    fs::create_dir_all(project.join("target/debug")).unwrap();
    fs::create_dir_all(project.join(".build/release")).unwrap();
    fs::create_dir_all(project.join("DerivedData/Build")).unwrap();
    fs::create_dir_all(project.join("sub/target")).unwrap();

    fs::write(project.join("src/main.rs"), "fn main() {}\n").unwrap();
    fs::write(project.join(".git/hooks/build.rs"), "evil git").unwrap();
    fs::write(project.join("target/debug/Cargo.toml"), "evil target").unwrap();
    fs::write(project.join(".build/release/Package.swift"), "evil swift").unwrap();
    fs::write(project.join("DerivedData/Build/a.xcconfig"), "evil xcode").unwrap();
    fs::write(project.join("sub/target/keep.txt"), "nested target stays").unwrap();

    let snap = create_snapshot(&project, &scratch, "proj").unwrap();
    assert!(snap.snapshot_dir().join("src/main.rs").is_file());
    assert!(snap.snapshot_dir().join("sub/target/keep.txt").is_file());
    for skipped in [".git", "target", ".build", "DerivedData"] {
        assert!(
            !snap.snapshot_dir().join(skipped).exists(),
            "top-level skipped dir {skipped} must not exist in snapshot_dir"
        );
    }

    // Excessive directory nesting (> MAX_DIR_DEPTH) is rejected cleanly.
    let deep = tmp.path().join("deep");
    let mut cur = deep.clone();
    for i in 0..=(MAX_DIR_DEPTH + 2) {
        cur = cur.join(format!("d{i}"));
    }
    fs::create_dir_all(&cur).unwrap();
    assert!(matches!(
        create_snapshot(&deep, &scratch, "deep"),
        Err(HostBuildError::InvalidPath { .. })
    ));
}
