//! Unit and real macOS `hdiutil` integration tests for [`HdiutilLocalCrypt`].

use std::fs;
use std::os::unix::fs::PermissionsExt;

use anclav_app::{AppError, LocalCrypt};
use anclav_domain::{DiskKey, EncryptionError, ProfileId};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::{HdiutilLocalCrypt, safe_volname};
use crate::layout::Layout;

#[test]
fn volname_is_safe_ascii_and_never_names_product() {
    let id = ProfileId::try_from("enclave-work-1").unwrap();
    let name = safe_volname(&id);
    assert!(name.starts_with("v-"));
    assert!(!name.to_lowercase().contains("enclave"));
    assert!(!name.to_lowercase().contains("anclav"));
    assert!(name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
}

#[test]
fn symlink_at_mountpoint_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let id = ProfileId::try_from("symtest").unwrap();
    let profile_dir = layout.profile(&id);
    fs::create_dir_all(&profile_dir).unwrap();
    fs::create_dir_all(layout.vault_bundle(&id)).unwrap();
    let decoy = dir.path().join("decoy");
    fs::create_dir_all(&decoy).unwrap();
    std::os::unix::fs::symlink(&decoy, layout.vault_mount(&id)).unwrap();

    let crypt = HdiutilLocalCrypt::new(layout);
    let key = DiskKey::generate(&mut StdRng::seed_from_u64(7));
    assert!(!crypt.is_mounted(&id));
    let err = crypt.mount(&id, &key).unwrap_err();
    assert!(matches!(
        err,
        AppError::Encryption(EncryptionError::Container(_) | EncryptionError::LocalUnsupported)
    ));
    let detach_err = crypt.detach(&id).unwrap_err();
    assert!(matches!(
        detach_err,
        AppError::Encryption(EncryptionError::Container(_))
    ));
}

#[test]
fn symlink_at_profile_dir_is_rejected_by_detach_and_is_mounted() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    fs::create_dir_all(layout.profiles()).unwrap();
    let decoy = dir.path().join("decoy-profile");
    fs::create_dir_all(decoy.join("mnt")).unwrap();
    let id = ProfileId::try_from("symprof").unwrap();
    std::os::unix::fs::symlink(&decoy, layout.profile(&id)).unwrap();

    let crypt = HdiutilLocalCrypt::new(layout);
    assert!(!crypt.is_mounted(&id));
    let err = crypt.detach(&id).unwrap_err();
    assert!(matches!(err, AppError::Encryption(EncryptionError::Container(_))));
    let rm_err = crypt.remove_container(&id).unwrap_err();
    assert!(matches!(
        rm_err,
        AppError::Encryption(EncryptionError::Container(_))
    ));
}

#[test]
fn remove_container_removes_bundle_ignores_missing_and_rejects_symlink() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let id = ProfileId::try_from("rmbundle").unwrap();
    let profile_dir = layout.profile(&id);
    fs::create_dir_all(&profile_dir).unwrap();
    let crypt = HdiutilLocalCrypt::new(layout.clone());

    // Missing bundle is a no-op.
    crypt.remove_container(&id).unwrap();

    // Regular directory bundle is removed.
    let bundle = layout.vault_bundle(&id);
    fs::create_dir_all(bundle.join("bands")).unwrap();
    fs::write(bundle.join("Info.plist"), b"plist").unwrap();
    crypt.remove_container(&id).unwrap();
    assert!(!bundle.exists());

    // Symlink at bundle path is rejected without touching its target.
    let decoy = dir.path().join("decoy-bundle");
    fs::create_dir_all(&decoy).unwrap();
    fs::write(decoy.join("keep"), b"keep").unwrap();
    std::os::unix::fs::symlink(&decoy, &bundle).unwrap();
    let err = crypt.remove_container(&id).unwrap_err();
    assert!(matches!(err, AppError::Encryption(EncryptionError::Container(_))));
    assert!(decoy.join("keep").exists());
}

#[test]
fn local_crypt_roundtrip_create_mount_write_detach_wrong_key_remount_and_cleanup() {
    struct DetachGuard<'a> {
        crypt: &'a HdiutilLocalCrypt,
        id: &'a ProfileId,
    }
    impl Drop for DetachGuard<'_> {
        fn drop(&mut self) {
            let _ = self.crypt.detach(self.id);
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let id = ProfileId::try_from("crypt-real").unwrap();
    let crypt = HdiutilLocalCrypt::new(layout.clone());
    if !cfg!(target_os = "macos") && crypt.available().is_err() {
        // Skip only on Linux environments without gocryptfs / /dev/fuse installed.
        return;
    }
    let _guard = DetachGuard {
        crypt: &crypt,
        id: &id,
    };

    crypt.available().unwrap();
    let right_key = DiskKey::generate(&mut StdRng::seed_from_u64(101));
    let wrong_key = DiskKey::generate(&mut StdRng::seed_from_u64(202));

    // Create AES-256 APFS sparsebundle (64 GiB sparse ceiling consumes minimal actual bytes).
    crypt.create(&id, &right_key, 64).unwrap();
    let bundle = layout.vault_bundle(&id);
    assert!(bundle.is_dir());
    let mode = fs::symlink_metadata(&bundle).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);
    assert!(!crypt.is_mounted(&id));
    let initial_usage = crypt.disk_usage_bytes(&id);
    assert!(initial_usage > 0, "sparsebundle reports real on-disk bytes");

    // Mount and write payload inside the encrypted volume.
    let mnt = crypt.mount(&id, &right_key).unwrap();
    if cfg!(target_os = "macos") {
        // A place that names neither the person (their home) nor the profile.
        let shown = mnt.to_string_lossy().into_owned();
        assert!(mnt.starts_with("/private/tmp"), "{shown}");
        assert!(!shown.contains(id.as_str()), "{shown}");
        assert!(!mnt.starts_with(dir.path()), "{shown}");
    } else {
        assert_eq!(mnt, layout.vault_mount(&id));
    }
    assert!(crypt.is_mounted(&id));
    // Refuses to remove a container while mounted.
    assert!(crypt.remove_container(&id).is_err());
    assert!(bundle.is_dir());
    // Idempotent mount when already mounted.
    assert_eq!(crypt.mount(&id, &right_key).unwrap(), mnt);

    let data_file = mnt.join("data.img");
    let payload = b"secret-vm-root-payload-42";
    fs::write(&data_file, payload).unwrap();
    assert_eq!(fs::read(&data_file).unwrap(), payload);

    // Detach locks container at rest and removes payload from mountpoint path.
    crypt.detach(&id).unwrap();
    assert!(!crypt.is_mounted(&id));
    assert!(
        !data_file.exists(),
        "encrypted data must not be visible when detached"
    );
    assert!(
        crypt.disk_usage_bytes(&id) > 0,
        "disk usage remains reported while stopped"
    );

    // Wrong key fails closed without mounting or leaking key material in the error.
    let err = crypt.mount(&id, &wrong_key).unwrap_err();
    assert!(
        matches!(err, AppError::Encryption(EncryptionError::Container(_))),
        "{err:?}"
    );
    let msg = err.to_string();
    assert!(!msg.contains(wrong_key.as_str()));
    assert!(!msg.contains(right_key.as_str()));
    assert!(!crypt.is_mounted(&id));

    // Right key remounts and reads exact payload back.
    let remounted = crypt.mount(&id, &right_key).unwrap();
    if cfg!(target_os = "macos") {
        assert!(!mnt.exists(), "the old place went with the detach");
    } else {
        assert_eq!(remounted, mnt);
    }
    assert!(crypt.is_mounted(&id));
    assert_eq!(fs::read(remounted.join("data.img")).unwrap(), payload);

    // Detach is idempotent and leaves no place behind.
    crypt.detach(&id).unwrap();
    assert!(!crypt.is_mounted(&id));
    assert!(!remounted.exists() || !cfg!(target_os = "macos"));
    crypt.detach(&id).unwrap();
}

#[test]
fn mount_recovers_interrupted_restore_backup_before_checking_container() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let id = ProfileId::try_from("enc-recover").unwrap();
    let profile_dir = layout.profile(&id);
    let backup = profile_dir.join(".pre-restore-backup-1");
    fs::create_dir_all(&backup).unwrap();
    fs::write(backup.join("marker"), b"ok").unwrap();

    let crypt = HdiutilLocalCrypt::new(layout.clone());
    let key = DiskKey::generate(&mut StdRng::seed_from_u64(303));
    // Mount will fail because the synthetic backup dir is not a real sparsebundle/gocryptfs dir,
    // but recovery must restore it to the live container path first.
    let _ = crypt.mount(&id, &key);
    assert!(layout.vault_bundle(&id).is_dir());
    assert_eq!(fs::read(layout.vault_bundle(&id).join("marker")).unwrap(), b"ok");
    assert!(!backup.exists());
}
