use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anclav_domain::BundleError;

use super::*;

#[test]
fn resolve_export_path_never_silently_overwrites_unconfirmed_anclav_file() {
    let dir = tempfile::tempdir().unwrap();
    let fresh = dir.path().join("work");
    assert_eq!(resolve_export_path(fresh), dir.path().join("work.anclav"));

    // If `taken.anclav` already exists, picking `taken` must not mutate to `taken.anclav`.
    let existing = dir.path().join("taken.anclav");
    fs::write(&existing, b"keep").unwrap();
    assert_eq!(
        resolve_export_path(dir.path().join("taken")),
        dir.path().join("taken")
    );
    // Explicitly picking `taken.anclav` (user confirmed overwrite in Save sheet) keeps it.
    assert_eq!(resolve_export_path(existing.clone()), existing);
}

#[test]
fn bundle_path_tokens_expire_after_ttl() {
    let paths = BundlePaths::default();
    let start = Instant::now();
    let token = BundlePaths::remember_at(&paths.export_dests, PathBuf::from("/tmp/a.anclav"), start);
    assert!(BundlePaths::peek_at(&paths.export_dests, &token, start + Duration::from_secs(60)).is_some());
    assert!(
        BundlePaths::peek_at(
            &paths.export_dests,
            &token,
            start + PATH_TOKEN_TTL + Duration::from_secs(1),
        )
        .is_none()
    );
}

#[test]
fn bundle_errors_map_to_structured_codes() {
    let e = command_error(&BundleError::PassphraseTooShort { min: 8 });
    assert_eq!(e.code, Code::Bundle);
    assert_eq!(e.params["why"], "passphraseTooShort");
    assert_eq!(e.params["min"], "8");

    let bad = command_error(&BundleError::InvalidPassphraseOrCorrupt);
    assert_eq!(bad.code, Code::Bundle);
    assert_eq!(bad.params["why"], "invalidPassphraseOrCorrupt");

    let enc = command_error(&BundleError::EncryptedDiskUnsupported);
    assert_eq!(enc.code, Code::Bundle);
    assert_eq!(enc.params["why"], "encryptedDiskUnsupported");

    let space = command_error(&BundleError::InsufficientDiskSpace);
    assert_eq!(space.code, Code::Bundle);
    assert_eq!(space.params["why"], "insufficientDiskSpace");

    let large = command_error(&BundleError::LargeDiskConfirmationRequired);
    assert_eq!(large.code, Code::Bundle);
    assert_eq!(large.params["why"], "largeDiskConfirmationRequired");

    let arch = command_error(&BundleError::DiskArchMismatch {
        source_arch: "aarch64".into(),
        target_arch: "x86_64".into(),
    });
    assert_eq!(arch.code, Code::Bundle);
    assert_eq!(arch.params["why"], "diskArchMismatch");
    assert_eq!(arch.params["source"], "aarch64");
    assert_eq!(arch.params["target"], "x86_64");

    assert_eq!(command_error(&BundleError::BrowserRunning).params["why"], "browserRunning");
    assert_eq!(command_error(&BundleError::DiskNeedsRecovery).params["why"], "diskNeedsRecovery");
    assert_eq!(command_error(&BundleError::StartMachineForUserData).params["why"], "startMachineForUserData");
    assert_eq!(command_error(&BundleError::NoUserData).params["why"], "noUserData");
}
