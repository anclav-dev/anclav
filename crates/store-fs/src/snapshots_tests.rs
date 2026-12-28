//! Filesystem tests for APFS copy-on-write snapshots, permissions, symlink rejection,
//! encrypted sparsebundle cloning, crash-safe swap rollback, and profile delete cleanup.

use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;

use anclav_app::{ProfileStore, SnapshotStore};
use anclav_domain::{ProfileId, SnapshotId};

use super::clone::{cow_clone_bundle, cow_clone_file};
use super::{FsSnapshots, META_FILE, swap_restored_in_place};
use crate::disks::DISK_FILE;
use crate::json::{PRIVATE_DIR, PRIVATE_FILE};
use crate::layout::Layout;
use crate::local_crypt::VAULT_BUNDLE;
use crate::profiles::FsProfiles;

fn profile_id(name: &str) -> ProfileId {
    ProfileId::try_from(name).unwrap()
}

fn snap_id(name: &str) -> SnapshotId {
    SnapshotId::try_from(name).unwrap()
}

#[test]
fn unencrypted_create_list_restore_permissions_and_delete() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let id = profile_id("work");
    let profile_dir = layout.profile(&id);
    fs::create_dir_all(&profile_dir).unwrap();

    let live_disk = profile_dir.join(DISK_FILE);
    let snapshots = FsSnapshots::new(layout.clone());
    assert!(!snapshots.has_disk(&id, false).unwrap());

    let v1 = vec![0x42u8; 64 * 1024];
    fs::write(&live_disk, &v1).unwrap();
    assert!(snapshots.has_disk(&id, false).unwrap());

    let s1 = snap_id("s-1000-aaaaaaaa");
    let m1 = snapshots
        .create(&id, &s1, "Before upgrade", 1_000, false)
        .unwrap();
    assert_eq!(m1.id, s1);
    assert_eq!(m1.name, "Before upgrade");
    assert!(!m1.encrypted);
    assert!(m1.size_bytes > 0);

    // Permissions: 0o700 dirs, 0o600 files.
    let snaps_dir = layout.snapshots(&id);
    let s1_dir = snaps_dir.join(s1.as_str());
    assert_eq!(
        fs::symlink_metadata(&snaps_dir).unwrap().permissions().mode() & 0o777,
        PRIVATE_DIR
    );
    assert_eq!(
        fs::symlink_metadata(&s1_dir).unwrap().permissions().mode() & 0o777,
        PRIVATE_DIR
    );
    assert_eq!(
        fs::symlink_metadata(s1_dir.join(META_FILE))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        PRIVATE_FILE
    );
    assert_eq!(
        fs::symlink_metadata(s1_dir.join(DISK_FILE))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        PRIVATE_FILE
    );

    // Mutate live disk and create a second snapshot.
    let v2 = vec![0x99u8; 32 * 1024];
    fs::write(&live_disk, &v2).unwrap();
    let s2 = snap_id("s-2000-bbbbbbbb");
    snapshots.create(&id, &s2, "After upgrade", 2_000, false).unwrap();

    // Stray `.creating-*` directory from an interrupted run must be ignored by `list`.
    fs::create_dir_all(snaps_dir.join(".creating-stale")).unwrap();

    let listed = snapshots.list(&id).unwrap();
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].id, s2);
    assert_eq!(listed[1].id, s1);

    // Overwrite live disk again, then restore s1 and verify exact bytes and snapshot retention.
    fs::write(&live_disk, b"broken-disk-state").unwrap();
    snapshots.restore(&id, &s1, false, None).unwrap();
    assert_eq!(fs::read(&live_disk).unwrap(), v1);
    assert_eq!(
        fs::symlink_metadata(&live_disk).unwrap().permissions().mode() & 0o777,
        PRIVATE_FILE
    );
    // Snapshot itself stays intact so the user can restore again.
    assert_eq!(fs::read(s1_dir.join(DISK_FILE)).unwrap(), v1);

    // No leftover `.restore-*` or `.pre-restore-backup-*` files in profile_dir.
    for entry in fs::read_dir(&profile_dir).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        assert!(!name.starts_with(".restore-"), "leftover staging: {name}");
        assert!(
            !name.starts_with(".pre-restore-backup-"),
            "leftover backup: {name}"
        );
    }

    assert!(snapshots.delete(&id, &s1).unwrap());
    assert!(!snapshots.delete(&id, &s1).unwrap());
    assert_eq!(snapshots.list(&id).unwrap().len(), 1);
}

#[test]
fn encrypted_sparsebundle_create_restore_and_permissions() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let id = profile_id("vaulted");
    let bundle = layout.vault_bundle(&id);
    fs::create_dir_all(bundle.join("bands")).unwrap();
    fs::write(bundle.join("Info.plist"), b"plist-v1").unwrap();
    fs::write(bundle.join("bands/0"), b"encrypted-band-v1").unwrap();

    let snapshots = FsSnapshots::new(layout.clone());
    assert!(snapshots.has_disk(&id, true).unwrap());
    assert!(!snapshots.has_disk(&id, false).unwrap());

    let s1 = snap_id("s-5000-cafebabe");
    let meta = snapshots.create(&id, &s1, "Encrypted base", 5_000, true).unwrap();
    assert!(meta.encrypted);
    assert_eq!(meta.logical_bytes, None);
    assert!(meta.size_bytes > 0);

    let snap_bundle = layout.snapshots(&id).join(s1.as_str()).join(VAULT_BUNDLE);
    assert_eq!(
        fs::symlink_metadata(&snap_bundle).unwrap().permissions().mode() & 0o777,
        PRIVATE_DIR
    );
    assert_eq!(
        fs::symlink_metadata(snap_bundle.join("bands/0"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        PRIVATE_FILE
    );

    // Mutate live sparsebundle, then restore.
    fs::write(bundle.join("bands/0"), b"corrupted-band").unwrap();
    fs::write(bundle.join("bands/1"), b"extra-band").unwrap();

    snapshots.restore(&id, &s1, true, None).unwrap();
    assert_eq!(fs::read(bundle.join("bands/0")).unwrap(), b"encrypted-band-v1");
    assert!(!bundle.join("bands/1").exists());
}

#[test]
fn swap_rollback_preserves_original_live_disk_when_commit_rename_fails() {
    let dir = tempfile::tempdir().unwrap();
    let live = dir.path().join("disk.raw");
    let staged = dir.path().join(".restore-s1");
    let backup = dir.path().join(".pre-restore-backup");

    fs::write(&live, b"precious-live-bytes").unwrap();
    fs::write(&staged, b"staged-snapshot-bytes").unwrap();

    let err = swap_restored_in_place(&live, &staged, &backup, |_from, _to| {
        Err(io::Error::other("simulated rename failure"))
    });
    assert!(err.is_err());
    assert_eq!(fs::read(&live).unwrap(), b"precious-live-bytes");
    assert!(!staged.exists(), "staged file must be cleaned up on failure");
    assert!(!backup.exists(), "backup must be moved back to live on failure");
}

#[test]
fn preexisting_destination_is_rejected_without_overwriting_and_cleans_staged() {
    let dir = tempfile::tempdir().unwrap();

    // Pre-existing file destination rejected by cow_clone_file.
    let src_file = dir.path().join("src.raw");
    let dst_file = dir.path().join("dst.raw");
    fs::write(&src_file, b"new-bytes").unwrap();
    fs::write(&dst_file, b"existing-bytes").unwrap();
    assert!(cow_clone_file(&src_file, &dst_file).is_err());
    assert_eq!(fs::read(&dst_file).unwrap(), b"existing-bytes");

    // Pre-existing directory destination rejected by cow_clone_bundle (never nests inside it).
    let src_dir = dir.path().join("src.sparsebundle");
    let dst_dir = dir.path().join("dst.sparsebundle");
    fs::create_dir_all(&src_dir).unwrap();
    fs::write(src_dir.join("Info.plist"), b"plist").unwrap();
    fs::create_dir_all(&dst_dir).unwrap();
    fs::write(dst_dir.join("keep"), b"untouched").unwrap();
    assert!(cow_clone_bundle(&src_dir, &dst_dir).is_err());
    assert_eq!(fs::read(dst_dir.join("keep")).unwrap(), b"untouched");
    assert!(!dst_dir.join("src.sparsebundle").exists());

    // Pre-existing backup_path rejected by swap_restored_in_place, cleaning staged and keeping live + backup.
    let live = dir.path().join("live.raw");
    let staged = dir.path().join(".restore-staged");
    let backup = dir.path().join(".pre-restore-existing");
    fs::write(&live, b"live-orig").unwrap();
    fs::write(&staged, b"staged-new").unwrap();
    fs::write(&backup, b"existing-backup").unwrap();
    assert!(swap_restored_in_place(&live, &staged, &backup, |from, to| fs::rename(from, to)).is_err());
    assert_eq!(fs::read(&live).unwrap(), b"live-orig");
    assert_eq!(fs::read(&backup).unwrap(), b"existing-backup");
    assert!(
        !staged.exists(),
        "staged must be cleaned up when backup_path collides"
    );
}

#[test]
fn symlinks_are_rejected_for_live_disk_and_sparsebundle_entries() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let id = profile_id("symlinked");
    let profile_dir = layout.profile(&id);
    fs::create_dir_all(&profile_dir).unwrap();

    let secret = dir.path().join("host-secret.raw");
    fs::write(&secret, b"host-data").unwrap();
    std::os::unix::fs::symlink(&secret, profile_dir.join(DISK_FILE)).unwrap();

    let snapshots = FsSnapshots::new(layout.clone());
    assert!(snapshots.has_disk(&id, false).is_err());
    assert!(
        snapshots
            .create(&id, &snap_id("s-1-abcd1234"), "Bad", 1, false)
            .is_err()
    );

    // Symlink inside an encrypted sparsebundle must also be refused.
    let enc_id = profile_id("symlink-bundle");
    let bundle = layout.vault_bundle(&enc_id);
    fs::create_dir_all(bundle.join("bands")).unwrap();
    std::os::unix::fs::symlink(&secret, bundle.join("bands/0")).unwrap();
    assert!(
        snapshots
            .create(&enc_id, &snap_id("s-2-abcd1234"), "BadBundle", 2, true)
            .is_err()
    );
}

#[test]
fn deleting_profile_removes_snapshots_directory_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let profiles = FsProfiles::new(layout.clone());
    let snapshots = FsSnapshots::new(layout.clone());

    let id = profile_id("ephemeral");
    let profile = crate::profiles::tests::profile("ephemeral");
    assert!(profiles.create(&profile).unwrap());
    fs::write(layout.profile(&id).join(DISK_FILE), b"disk-data").unwrap();
    snapshots
        .create(&id, &snap_id("s-10-11223344"), "Snap", 10, false)
        .unwrap();
    assert!(layout.snapshots(&id).is_dir());

    profiles.delete(&id).unwrap();
    assert!(!layout.profile(&id).exists());
    assert!(!layout.snapshots(&id).exists());
}

#[test]
fn purge_stale_temp_dirs_removes_creating_and_deleting_and_refuses_symlinks() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let id = profile_id("stale-purge");
    let profile_dir = layout.profile(&id);
    fs::create_dir_all(&profile_dir).unwrap();
    fs::write(profile_dir.join(DISK_FILE), b"disk-bytes").unwrap();

    let snapshots = FsSnapshots::new(layout.clone());
    let valid = snap_id("s-1000-12345678");
    snapshots.create(&id, &valid, "Valid", 1_000, false).unwrap();

    let snaps_dir = layout.snapshots(&id);
    let stale_create = snaps_dir.join(".creating-s-1-dead");
    let stale_delete = snaps_dir.join(".deleting-s-2-beef");
    fs::create_dir_all(&stale_create).unwrap();
    fs::write(stale_create.join(DISK_FILE), b"plaintext-leftover").unwrap();
    fs::create_dir_all(&stale_delete).unwrap();
    fs::write(stale_delete.join(DISK_FILE), b"plaintext-deleting").unwrap();

    snapshots.purge_stale_temp_dirs(&id).unwrap();
    assert!(!stale_create.exists());
    assert!(!stale_delete.exists());
    assert_eq!(snapshots.list(&id).unwrap().len(), 1);

    // Symlinked `.creating-*` entry must be refused without touching its target.
    let outside = dir.path().join("outside-dir");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("keep"), b"safe").unwrap();
    std::os::unix::fs::symlink(&outside, snaps_dir.join(".creating-symlink")).unwrap();
    assert!(snapshots.purge_stale_temp_dirs(&id).is_err());
    assert!(outside.join("keep").exists());
}

#[test]
fn purge_stale_temp_dirs_scrubs_restore_and_conditional_pre_restore_backups() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let id = profile_id("restore-purge");
    let profile_dir = layout.profile(&id);
    fs::create_dir_all(&profile_dir).unwrap();
    let snapshots = FsSnapshots::new(layout);

    // A restore cut short between its renames: no live disk, the old one
    // aside. It goes back in place; the partial copy goes.
    let stale_restore = profile_dir.join(".restore-s1-dead");
    let backup = profile_dir.join(".pre-restore-backup-beef");
    fs::write(&stale_restore, b"partial-restore").unwrap();
    fs::write(&backup, b"only-live-copy").unwrap();
    snapshots.purge_stale_temp_dirs(&id).unwrap();
    assert!(!stale_restore.exists());
    assert!(!backup.exists());
    assert_eq!(fs::read(profile_dir.join(DISK_FILE)).unwrap(), b"only-live-copy");

    // With a live disk, a `.pre-restore-backup-*` is only a leftover.
    fs::write(&backup, b"older").unwrap();
    let stale_restore_dir = profile_dir.join(".restore-s2-cafe");
    fs::create_dir_all(&stale_restore_dir).unwrap();
    snapshots.purge_stale_temp_dirs(&id).unwrap();
    assert!(!stale_restore_dir.exists());
    assert!(!backup.exists());
}

#[test]
fn cow_clone_file_preserves_sparse_holes() {
    use std::io::Write;
    use std::os::unix::fs::MetadataExt;

    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("sparse.raw");
    let dst = dir.path().join("cloned.raw");
    let mut f = fs::File::create(&src).unwrap();
    f.write_all(b"header-bytes").unwrap();
    f.set_len(64 * 1024 * 1024).unwrap();
    f.sync_all().unwrap();
    drop(f);

    cow_clone_file(&src, &dst).unwrap();
    let meta = fs::metadata(&dst).unwrap();
    assert_eq!(meta.len(), 64 * 1024 * 1024);
    assert!(
        meta.blocks() * 512 < 8 * 1024 * 1024,
        "sparse clone unexpectedly allocated {} bytes",
        meta.blocks() * 512
    );
}

#[test]
fn a_start_after_a_restore_cut_short_boots_the_old_disk_not_a_fresh_one() {
    use anclav_app::{BaseImage, MachineDisks};

    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let id = profile_id("restore-crash");
    let profile_dir = layout.profile(&id);
    fs::create_dir_all(&profile_dir).unwrap();
    fs::write(
        profile_dir.join(".pre-restore-backup-1-2-3"),
        b"the person's disk",
    )
    .unwrap();
    fs::write(profile_dir.join(".restore-s1-1-2-3"), b"half a snapshot").unwrap();
    let image_dir = dir.path().join("image");
    fs::create_dir_all(&image_dir).unwrap();
    fs::write(image_dir.join("rootfs.raw"), b"a fresh image").unwrap();
    let image = BaseImage {
        id: "img".into(),
        rootfs: image_dir.join("rootfs.raw"),
        kernel: std::path::PathBuf::new(),
        initrd: std::path::PathBuf::new(),
        kernel_release: String::new(),
        base_fs_uuid: String::new(),
        system_layer: None,
        browser_layer: None,
        guest_protocol: None,
    };
    let disk = crate::FsDisks::new(layout).ensure(&id, &image, 1).unwrap();
    let kept = fs::read(&disk).unwrap();
    assert!(kept.starts_with(b"the person's disk"), "a fresh disk was made");
}

#[path = "snapshots_size_tests.rs"]
mod size;
