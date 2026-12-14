use std::fs;
use std::io::{Cursor, Read};
use std::os::unix::fs::{PermissionsExt, symlink};

use anclav_app::{HarnessCache, HarnessCacheCleared};
use anclav_domain::{Digest, Harness, HarnessCacheKey, sha256_hex};

use super::*;

#[test]
fn stores_verifies_reads_and_sets_private_permissions() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("cache/harnesses");
    let cache = FsHarnessCache::new(root.clone());
    let key = HarnessCacheKey::new(Harness::ClaudeCode, "linux-arm64", "2.1.337").unwrap();
    let payload = b"claude-binary-contents-123456";
    let expected = Digest::Sha256(sha256_hex(payload));

    assert!(!cache.is_cached(&key, &expected).unwrap());
    let entry = cache
        .store(&key, &expected, &mut Cursor::new(payload.as_slice()))
        .unwrap();
    assert_eq!(entry.size, payload.len() as u64);
    assert_eq!(entry.sha256, sha256_hex(payload));
    assert!(cache.is_cached(&key, &expected).unwrap());

    // Permissions: 0o700 dir, 0o600 files.
    let dir = root.join("claude-code/linux-arm64/2.1.337");
    assert_eq!(fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
    assert_eq!(
        fs::metadata(dir.join("artifact")).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        fs::metadata(dir.join("manifest.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );

    // Verified read returns rewound open FD with exact bytes.
    let mut opened = cache.open_verified(&key, &expected).unwrap().unwrap();
    let mut got = Vec::new();
    opened.reader.read_to_end(&mut got).unwrap();
    assert_eq!(got, payload);
    assert_eq!(opened.manifest.sha256, sha256_hex(payload));
}

#[test]
fn refuses_wrong_digest_on_write_and_leaves_cache_empty() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = FsHarnessCache::new(tmp.path().join("cache/harnesses"));
    let key = HarnessCacheKey::new(Harness::Kimi, "linux-arm64", "2.9.1").unwrap();
    let wrong = Digest::Sha256("0".repeat(64));

    assert!(
        cache
            .store(&key, &wrong, &mut Cursor::new(b"tampered".as_slice()))
            .is_err()
    );
    assert!(!cache.is_cached(&key, &wrong).unwrap());
    assert_eq!(cache.summary().unwrap().count, 0);
}

#[test]
fn tampered_artifact_is_deleted_and_refused_on_read() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("cache/harnesses");
    let cache = FsHarnessCache::new(root.clone());
    let key = HarnessCacheKey::new(Harness::OpenCode, "linux-arm64", "2.2.5").unwrap();
    let payload = b"original-opencode-tarball";
    let expected = Digest::Sha256(sha256_hex(payload));

    cache
        .store(&key, &expected, &mut Cursor::new(payload.as_slice()))
        .unwrap();

    // Flip one byte on disk to simulate corruption/tampering.
    let artifact_path = root.join("opencode/linux-arm64/2.2.5/artifact");
    let mut mutated = payload.to_vec();
    mutated[0] ^= 0xff;
    fs::write(&artifact_path, mutated).unwrap();

    assert!(
        cache.open_verified(&key, &expected).unwrap().is_none(),
        "tampered file must be refused"
    );
    assert!(
        !root.join("opencode/linux-arm64/2.2.5").exists(),
        "corrupt entry must be deleted fail-closed"
    );
}

#[test]
fn symlinked_artifact_is_rejected_and_deleted_on_read() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("cache/harnesses");
    let cache = FsHarnessCache::new(root.clone());
    let key = HarnessCacheKey::new(Harness::Copilot, "linux-arm64", "1.0.122").unwrap();
    let payload = b"copilot-archive";
    let expected = Digest::Sha256(sha256_hex(payload));
    cache
        .store(&key, &expected, &mut Cursor::new(payload.as_slice()))
        .unwrap();

    let outside = tmp.path().join("outside");
    fs::write(&outside, payload).unwrap();
    let artifact_path = root.join("copilot/linux-arm64/1.0.122/artifact");
    fs::remove_file(&artifact_path).unwrap();
    symlink(&outside, &artifact_path).unwrap();

    assert!(cache.open_verified(&key, &expected).unwrap().is_none());
    assert!(outside.exists(), "symlink target must never be deleted");
    assert!(!root.join("copilot/linux-arm64/1.0.122").exists());
}

#[test]
fn storing_newer_version_prunes_older_version_and_clear_removes_all() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("cache/harnesses");
    let cache = FsHarnessCache::new(root.clone());

    let old_key = HarnessCacheKey::new(Harness::Codex, "linux-arm64", "0.170.0").unwrap();
    let old_bytes = b"old-codex";
    let old_digest = Digest::Sha256(sha256_hex(old_bytes));
    cache
        .store(&old_key, &old_digest, &mut Cursor::new(old_bytes.as_slice()))
        .unwrap();
    assert!(root.join("codex/linux-arm64/0.170.0").is_dir());

    let new_key = HarnessCacheKey::new(Harness::Codex, "linux-arm64", "0.174.0").unwrap();
    let new_bytes = b"new-codex-longer";
    let new_digest = Digest::Sha256(sha256_hex(new_bytes));
    cache
        .store(&new_key, &new_digest, &mut Cursor::new(new_bytes.as_slice()))
        .unwrap();

    assert!(!root.join("codex/linux-arm64/0.170.0").exists(), "old pruned");
    assert!(root.join("codex/linux-arm64/0.174.0").is_dir(), "new kept");

    let summary = cache.summary().unwrap();
    assert_eq!(summary.count, 1);
    assert_eq!(summary.total_bytes, new_bytes.len() as u64);

    let cleared = cache.clear().unwrap();
    assert_eq!(
        cleared,
        HarnessCacheCleared {
            count: 1,
            bytes: new_bytes.len() as u64,
        }
    );
    assert_eq!(cache.summary().unwrap().count, 0);
}

#[test]
fn intermediate_and_root_symlinks_never_delete_outside_targets() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("cache/harnesses");
    let cache = FsHarnessCache::new(root.clone());

    // Create a victim directory outside cache with a version folder & file inside it.
    let victim = tmp.path().join("victim");
    let victim_ver = victim.join("0.174.0");
    fs::create_dir_all(&victim_ver).unwrap();
    let victim_file = victim_ver.join("precious.txt");
    fs::write(&victim_file, b"keep-me").unwrap();

    // Replace intermediate `<root>/codex/linux-arm64` with a symlink to `victim`.
    fs::create_dir_all(root.join("codex")).unwrap();
    let arch_link = root.join("codex/linux-arm64");
    symlink(&victim, &arch_link).unwrap();

    let key = HarnessCacheKey::new(Harness::Codex, "linux-arm64", "0.174.0").unwrap();
    let digest = Digest::Sha256("a".repeat(64));
    assert!(!cache.is_cached(&key, &digest).unwrap());
    assert!(cache.open_verified(&key, &digest).unwrap().is_none());
    assert!(
        fs::symlink_metadata(&arch_link).is_err(),
        "intermediate symlink itself is unlinked"
    );
    assert!(
        victim_file.exists(),
        "target outside cache root must never be deleted"
    );

    // Symlinked cache root is refused across every method without touching its target.
    let symlinked_root = tmp.path().join("linked-root");
    symlink(&victim, &symlinked_root).unwrap();
    let bad_cache = FsHarnessCache::new(symlinked_root);
    assert!(bad_cache.summary().is_err());
    assert!(bad_cache.is_cached(&key, &digest).is_err());
    assert!(bad_cache.open_verified(&key, &digest).is_err());
    assert!(
        bad_cache
            .store(&key, &digest, &mut Cursor::new(b"x".as_slice()))
            .is_err()
    );
    assert!(bad_cache.clear().is_err());
    assert!(victim_file.exists(), "root symlink target untouched");
}
