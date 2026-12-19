use std::sync::atomic::AtomicBool;

use super::*;
use crate::manifest::{SigningKey, sha256_hex};
use crate::test_server::TestServer;

fn sample_manifest(url: &str, payload: &[u8]) -> AppUpdateManifest {
    AppUpdateManifest {
        format: FORMAT,
        version: "0.1.1".into(),
        published_at: Some("2026-12-14T12:00:00Z".into()),
        notes: Some("In-app updates and performance polish.".into()),
        release_url: "https://github.com/anclav-dev/anclav/releases/tag/v0.1.1".into(),
        macos_arm64: AppUpdateAsset {
            file: "anclav-0.1.1-macos-arm64.app.tar.gz".into(),
            url: url.into(),
            bytes: payload.len() as u64,
            sha256: sha256_hex(payload),
        },
        linux_x86_64: None,
        linux_arm64: None,
    }
}

#[test]
fn signed_manifest_verifies_and_rejects_tampering_or_wrong_key() {
    let (key, _) = SigningKey::generate().unwrap();
    let (other, _) = SigningKey::generate().unwrap();
    let payload = b"fake-app-archive-bytes";
    let manifest = sample_manifest(
        "https://github.com/anclav-dev/anclav/releases/download/v0.1.1/anclav-0.1.1-macos-arm64.app.tar.gz",
        payload,
    );
    let bytes = manifest.to_bytes().unwrap();
    let sig = key.sign(&bytes);

    let verified = AppUpdateManifest::parse_and_verify(&key.public_key(), &bytes, &sig, false).unwrap();
    assert_eq!(verified, manifest);

    assert!(matches!(
        AppUpdateManifest::parse_and_verify(&other.public_key(), &bytes, &sig, false),
        Err(ReleaseError::BadSignature)
    ));
    let mut tampered = bytes.clone();
    tampered[0] ^= 0x01;
    assert!(matches!(
        AppUpdateManifest::parse_and_verify(&key.public_key(), &tampered, &sig, false),
        Err(ReleaseError::BadSignature)
    ));
}

#[test]
fn rejects_non_allowlisted_asset_urls_and_bad_filenames() {
    let (key, _) = SigningKey::generate().unwrap();
    let payload = b"abc";
    for bad_url in [
        "https://evil.example/anclav-0.1.1-macos-arm64.app.tar.gz",
        "https://anclav.sh/updates/macos/aarch64/anclav-0.1.1-macos-arm64.app.tar.gz",
        "http://github.com/anclav-dev/anclav/releases/download/v0.1.1/a.app.tar.gz",
        "https://github.com/other/repo/releases/download/v0.1.1/a.app.tar.gz",
    ] {
        let m = sample_manifest(bad_url, payload);
        let bytes = m.to_bytes().unwrap();
        let sig = key.sign(&bytes);
        assert!(matches!(
            AppUpdateManifest::parse_and_verify(&key.public_key(), &bytes, &sig, false),
            Err(ReleaseError::Malformed(_))
        ));
    }
}

#[test]
fn fetches_signed_manifest_and_downloads_verified_archive_with_progress() {
    let (key, _) = SigningKey::generate().unwrap();
    let payload = vec![0x5a_u8; 64 * 1024];
    let archive_path = "anclav-0.1.1-macos-arm64.app.tar.gz";

    let server_for_asset = TestServer::start(&[(archive_path, payload.as_slice())]);
    let asset_url = format!("{}/{archive_path}", server_for_asset.base);
    let manifest = sample_manifest(&asset_url, &payload);
    let manifest_bytes = manifest.to_bytes().unwrap();
    let sig = key.sign(&manifest_bytes);

    let meta_server = TestServer::start(&[
        (APP_UPDATE_MANIFEST_FILE, manifest_bytes.as_slice()),
        (APP_UPDATE_SIGNATURE_FILE, sig.as_bytes()),
    ]);
    let fetched = fetch_signed_app_manifest_inner(&meta_server.base, &key.public_key(), true).unwrap();
    assert_eq!(fetched, manifest);

    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join(archive_path);
    let mut seen = Vec::new();
    let cancel = AtomicBool::new(false);
    download_verified_app_archive_inner(
        &fetched.macos_arm64,
        &dest,
        &mut |done, total| seen.push((done, total)),
        &cancel,
        true,
    )
    .unwrap();
    assert_eq!(fs::read(&dest).unwrap(), payload);
    assert_eq!(seen.last(), Some(&(payload.len() as u64, payload.len() as u64)));

    // Corrupt hash is refused and leaves no output file behind.
    let mut bad_asset = fetched.macos_arm64.clone();
    bad_asset.sha256 = "0".repeat(64);
    let dest_bad = dir.path().join("bad.app.tar.gz");
    assert!(matches!(
        download_verified_app_archive_inner(&bad_asset, &dest_bad, &mut |_, _| {}, &cancel, true),
        Err(ReleaseError::Damaged(_))
    ));
    assert!(!dest_bad.exists());
}

#[test]
fn proxy_base_url_formats_os_and_arch() {
    assert_eq!(
        app_update_proxy_base_for("macos", "aarch64"),
        "https://anclav.sh/updates/macos/aarch64"
    );
    assert_eq!(
        app_update_proxy_base_for("linux", "x86_64"),
        "https://anclav.sh/updates/linux/x86_64"
    );
    assert_eq!(
        app_update_proxy_base(),
        format!(
            "https://anclav.sh/updates/{}/{}",
            std::env::consts::OS,
            std::env::consts::ARCH
        )
    );
}

#[test]
fn signed_manifest_uses_primary_proxy_and_falls_back_to_github_on_failure() {
    let (key, _) = SigningKey::generate().unwrap();
    let (wrong_key, _) = SigningKey::generate().unwrap();
    let payload = b"signed-archive-payload";
    let asset_url =
        "https://github.com/anclav-dev/anclav/releases/download/v0.1.1/anclav-0.1.1-macos-arm64.app.tar.gz";

    let mut primary_manifest = sample_manifest(asset_url, payload);
    primary_manifest.version = "0.1.2".into();
    let primary_bytes = primary_manifest.to_bytes().unwrap();
    let primary_sig = key.sign(&primary_bytes);

    let fallback_manifest = sample_manifest(asset_url, payload);
    let fallback_bytes = fallback_manifest.to_bytes().unwrap();
    let fallback_sig = key.sign(&fallback_bytes);

    let fallback_server = TestServer::start(&[
        (APP_UPDATE_MANIFEST_FILE, fallback_bytes.as_slice()),
        (APP_UPDATE_SIGNATURE_FILE, fallback_sig.as_bytes()),
    ]);

    // 1. Primary succeeds -> returns primary without hitting fallback.
    let ok_primary = TestServer::start(&[
        (APP_UPDATE_MANIFEST_FILE, primary_bytes.as_slice()),
        (APP_UPDATE_SIGNATURE_FILE, primary_sig.as_bytes()),
    ]);
    let from_proxy = fetch_signed_app_manifest_with_fallback_inner(
        &ok_primary.base,
        &fallback_server.base,
        &key.public_key(),
        true,
    )
    .unwrap();
    assert_eq!(from_proxy, primary_manifest);
    assert!(fallback_server.with(|s| s.asked.is_empty()));

    // 2. Primary returns 404 -> falls back to GitHub Releases server.
    let missing_primary = TestServer::start(&[]);
    let from_fallback = fetch_signed_app_manifest_with_fallback_inner(
        &missing_primary.base,
        &fallback_server.base,
        &key.public_key(),
        true,
    )
    .unwrap();
    assert_eq!(from_fallback, fallback_manifest);

    // 3. Primary serves bad signature -> falls back to GitHub Releases server.
    let bad_sig = wrong_key.sign(&primary_bytes);
    let bad_sig_primary = TestServer::start(&[
        (APP_UPDATE_MANIFEST_FILE, primary_bytes.as_slice()),
        (APP_UPDATE_SIGNATURE_FILE, bad_sig.as_bytes()),
    ]);
    let recovered = fetch_signed_app_manifest_with_fallback_inner(
        &bad_sig_primary.base,
        &fallback_server.base,
        &key.public_key(),
        true,
    )
    .unwrap();
    assert_eq!(recovered, fallback_manifest);
}
