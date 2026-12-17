//! Unit and loopback HTTP tests for [`crate::camoufox_download`].

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::atomic::AtomicBool;
use std::thread;

use super::*;

/// A digest for downloads that fail before it is checked.
const NO_DIGEST: &str = "0000000000000000000000000000000000000000000000000000000000000000";

fn sample_zip_bytes(size: usize) -> Vec<u8> {
    let mut data = vec![b'A'; size.max(4)];
    data[..4].copy_from_slice(ZIP_LOCAL_HEADER_MAGIC);
    data
}

fn serve_once(response: Vec<u8>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            loop {
                let mut line = String::new();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) if line == "\r\n" => break,
                    Ok(_) => {}
                }
            }
            let _ = stream.write_all(&response);
            let _ = stream.flush();
        }
    });
    format!("http://{addr}/camoufox.zip")
}

fn http_ok(body: &[u8]) -> Vec<u8> {
    let mut resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    resp.extend_from_slice(body);
    resp
}

#[test]
fn downloads_verified_zip_reports_progress_and_checks_sha256() {
    let body = sample_zip_bytes(400_000);
    let expected_sha = crate::sha256_hex(&body);
    let url = serve_once(http_ok(&body));
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("camoufox.zip.part");
    let cancel = AtomicBool::new(false);
    let mut events = Vec::new();

    let got = CamoufoxDownloader::new()
        .download_url(
            "v159.0-beta.44",
            &url,
            Some(body.len() as u64),
            &expected_sha,
            &dest,
            &mut |done, total| events.push((done, total)),
            &cancel,
        )
        .unwrap();

    assert_eq!(got.tag, "v159.0-beta.44");
    assert_eq!(got.sha256, expected_sha);
    assert_eq!(got.bytes, body.len() as u64);
    assert!(!events.is_empty());
    assert_eq!(
        events.last().copied(),
        Some((body.len() as u64, body.len() as u64))
    );
    assert_eq!(fs::read(&dest).unwrap(), body);
}

#[test]
fn follows_allowlisted_redirect_and_rejects_disallowed_redirect_host() {
    let body = sample_zip_bytes(4096);
    let expected_sha = crate::sha256_hex(&body);
    let target_url = serve_once(http_ok(&body));
    let redir_resp = format!(
        "HTTP/1.1 302 Found\r\nLocation: {target_url}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )
    .into_bytes();
    let start_url = serve_once(redir_resp);

    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("redir.zip.part");
    let cancel = AtomicBool::new(false);
    let got = CamoufoxDownloader::new()
        .download_url(
            "v159.0-beta.44",
            &start_url,
            None,
            &expected_sha,
            &dest,
            &mut |_, _| {},
            &cancel,
        )
        .unwrap();
    assert_eq!(got.sha256, expected_sha);

    // Redirect to a non-allowlisted host MUST be rejected.
    let evil_redir = b"HTTP/1.1 302 Found\r\nLocation: https://evil.example/camoufox.zip\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec();
    let evil_start = serve_once(evil_redir);
    let err = CamoufoxDownloader::new()
        .download_url(
            "v159.0-beta.44",
            &evil_start,
            None,
            NO_DIGEST,
            &dir.path().join("evil.part"),
            &mut |_, _| {},
            &cancel,
        )
        .unwrap_err();
    assert_eq!(err, BrowserUpdateError::Malformed);
}

#[test]
fn rejects_sha256_mismatch_invalid_zip_magic_and_removes_partial_file() {
    let body = sample_zip_bytes(8192);
    let url = serve_once(http_ok(&body));
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("bad-sha.part");
    let cancel = AtomicBool::new(false);

    let err = CamoufoxDownloader::new()
        .download_url(
            "v159.0-beta.44",
            &url,
            None,
            &"0".repeat(64),
            &dest,
            &mut |_, _| {},
            &cancel,
        )
        .unwrap_err();
    assert_eq!(err, BrowserUpdateError::ChecksumMismatch);
    assert!(!dest.exists(), "partial file removed on checksum mismatch");

    // Non-ZIP bytes (HTML/text) must fail immediately with InvalidArchive.
    let html_url = serve_once(http_ok(b"<html>not a zip</html>"));
    let html_dest = dir.path().join("not-zip.part");
    let err = CamoufoxDownloader::new()
        .download_url(
            "v159.0-beta.44",
            &html_url,
            None,
            NO_DIGEST,
            &html_dest,
            &mut |_, _| {},
            &cancel,
        )
        .unwrap_err();
    assert_eq!(err, BrowserUpdateError::InvalidArchive);
    assert!(!html_dest.exists());
}

#[test]
fn enforces_size_cap_and_cooperative_cancellation() {
    let body = sample_zip_bytes(2048);
    let url = serve_once(http_ok(&body));
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("too-big.part");
    let cancel = AtomicBool::new(false);

    let err = CamoufoxDownloader::with_max_bytes(1024)
        .download_url(
            "v159.0-beta.44",
            &url,
            None,
            NO_DIGEST,
            &dest,
            &mut |_, _| {},
            &cancel,
        )
        .unwrap_err();
    assert_eq!(err, BrowserUpdateError::TooLarge);
    assert!(!dest.exists());

    // Cooperative cancel before request begins.
    let cancel_now = AtomicBool::new(true);
    let cancel_dest = dir.path().join("cancelled.part");
    let err = CamoufoxDownloader::new()
        .download_url(
            "v159.0-beta.44",
            "https://github.com/daijro/camoufox/releases/download/v159.0-beta.44/camoufox.zip",
            None,
            NO_DIGEST,
            &cancel_dest,
            &mut |_, _| {},
            &cancel_now,
        )
        .unwrap_err();
    assert_eq!(err, BrowserUpdateError::Cancelled);
    assert!(!cancel_dest.exists());
}

#[test]
fn enforces_strict_host_allowlist_and_https_only_for_remote_urls() {
    for ok in [
        "https://github.com/daijro/camoufox/releases/download/v159.0-beta.44/camoufox.zip",
        "https://objects.githubusercontent.com/github-production-release-asset-123/file.zip",
        "https://release-assets.githubusercontent.com/github-production-release-asset-123/file.zip",
    ] {
        assert!(validate_download_url(ok).is_ok(), "{ok}");
    }
    for bad in [
        "http://github.com/daijro/camoufox/releases/download/v159.0-beta.44/camoufox.zip",
        "https://evil.example/camoufox.zip",
        "https://github.com.evil.example/camoufox.zip",
        "https://user:pass@github.com/daijro/camoufox/releases/download/v159.0-beta.44/camoufox.zip",
        "ftp://github.com/camoufox.zip",
    ] {
        assert_eq!(
            validate_download_url(bad).err(),
            Some(BrowserUpdateError::Malformed),
            "{bad}"
        );
    }
}

#[test]
fn a_release_without_a_digest_is_never_downloaded() {
    let release = CamoufoxRelease {
        tag_name: "v159.0-beta.44".into(),
        name: None,
        published_at: None,
        html_url: None,
        release_notes: String::new(),
        prerelease: true,
        has_arm64_asset: true,
        asset_name: Some("camoufox-lin.arm64.zip".into()),
        // Never asked: refused before any request.
        asset_url: Some("https://github.com/daijro/camoufox/releases/download/v159.0-beta.44/x.zip".into()),
        asset_bytes: Some(1),
        asset_sha256: None,
    };
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("no-digest.part");
    let err = CamoufoxDownloader::new()
        .download(&release, &dest, &mut |_, _| {}, &AtomicBool::new(false))
        .unwrap_err();
    assert_eq!(err, BrowserUpdateError::ChecksumMismatch);
    assert!(!dest.exists());
}
