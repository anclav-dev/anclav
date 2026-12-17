//! Unit and loopback HTTP tests for [`crate::camoufox`].

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;

use super::*;

struct MockServer {
    url: String,
    seen_headers: Arc<Mutex<Vec<String>>>,
}

impl MockServer {
    fn start(status: &str, body: Vec<u8>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let seen_headers = Arc::new(Mutex::new(Vec::new()));
        let headers_ref = Arc::clone(&seen_headers);
        let status = status.to_owned();
        thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut req_line = String::new();
                let _ = reader.read_line(&mut req_line);
                let mut captured = Vec::new();
                loop {
                    let mut line = String::new();
                    match reader.read_line(&mut line) {
                        Ok(0) | Err(_) => break,
                        Ok(_) if line == "\r\n" => break,
                        Ok(_) => captured.push(line.trim().to_owned()),
                    }
                }
                *headers_ref.lock().unwrap() = captured;
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&body);
                let _ = stream.flush();
            }
        });
        Self {
            url: format!("http://{addr}/repos/daijro/camoufox/releases?per_page=10"),
            seen_headers,
        }
    }
}

#[test]
fn skips_drafts_and_selects_highest_version_with_lin_arm64_asset() {
    let payload = serde_json::json!([
        {
            "tag_name": "v160.0-beta.2",
            "name": "Draft release",
            "draft": true,
            "prerelease": true,
            "assets": [{ "name": "camoufox-160.0-beta.2-lin.arm64.zip" }]
        },
        {
            "tag_name": "v160.0-beta.1",
            "name": "Windows only build",
            "draft": false,
            "prerelease": true,
            "assets": [{ "name": "camoufox-160.0-beta.1-win.x86_64.zip" }]
        },
        {
            "tag_name": "v158.0.5",
            "name": "Backport published after newer beta",
            "draft": false,
            "prerelease": false,
            "assets": [{ "name": "camoufox-158.0.5-lin.arm64.zip" }]
        },
        {
            "tag_name": "v159.0-beta.44",
            "name": "Camoufox v159.0-beta.44",
            "published_at": "2026-12-10T12:00:00Z",
            "html_url": "https://github.com/daijro/camoufox/releases/tag/v159.0-beta.44",
            "body": "Updated Firefox core\nFixed WebGL",
            "draft": false,
            "prerelease": true,
            "assets": [
                { "name": "camoufox-159.0-beta.44-lin.x86_64.zip" },
                { "name": "camoufox-159.0-beta.44-lin.arm64.zip" }
            ]
        }
    ]);
    let srv = MockServer::start("200 OK", serde_json::to_vec(&payload).unwrap());
    let checker = CamoufoxReleaseCheck::with_url(&srv.url).unwrap();
    let release = checker.check().unwrap();
    assert_eq!(release.tag_name, "v159.0-beta.44");
    assert_eq!(release.name.as_deref(), Some("Camoufox v159.0-beta.44"));
    assert_eq!(release.published_at.as_deref(), Some("2026-12-10T12:00:00Z"));
    assert_eq!(
        release.html_url.as_deref(),
        Some("https://github.com/daijro/camoufox/releases/tag/v159.0-beta.44")
    );
    assert_eq!(release.release_notes, "Updated Firefox core\nFixed WebGL");
    assert!(release.prerelease);
    assert!(release.has_arm64_asset);
    assert!(is_newer_tag(PINNED_CAMOUFOX_TAG, &release.tag_name));

    let headers = srv.seen_headers.lock().unwrap();
    assert!(
        headers
            .iter()
            .any(|h| h.eq_ignore_ascii_case("user-agent: anclav")),
        "expected User-Agent: anclav, got {headers:?}"
    );
    assert!(
        headers
            .iter()
            .any(|h| h.eq_ignore_ascii_case("accept: application/vnd.github+json")),
        "expected Accept header, got {headers:?}"
    );
}

#[test]
fn falls_back_to_highest_published_release_when_no_arm64_asset_present() {
    let payload = serde_json::json!([
        {
            "tag_name": "v158.0.5",
            "name": "Older backport",
            "draft": false,
            "assets": [{ "name": "camoufox-158.0.5-win.x86_64.zip" }]
        },
        {
            "tag_name": "v160.0-beta.1",
            "name": "Camoufox 160 beta 1",
            "html_url": "http://evil.example/not-github",
            "body": "Early Windows build",
            "draft": false,
            "prerelease": true,
            "assets": [{ "name": "camoufox-160.0-beta.1-win.x86_64.zip" }]
        }
    ]);
    let srv = MockServer::start("200 OK", serde_json::to_vec(&payload).unwrap());
    let checker = CamoufoxReleaseCheck::with_url(&srv.url).unwrap();
    let release = checker.check().unwrap();
    assert_eq!(release.tag_name, "v160.0-beta.1");
    assert!(!release.has_arm64_asset);
    assert_eq!(release.html_url, None, "non-GitHub html_url is discarded");
}

#[test]
fn classifies_http_rate_limit_not_found_unreachable_and_malformed_errors() {
    let srv_429 = MockServer::start("429 Too Many Requests", b"{}".to_vec());
    let checker_429 = CamoufoxReleaseCheck::with_url(&srv_429.url).unwrap();
    assert_eq!(checker_429.check().unwrap_err(), BrowserUpdateError::RateLimited);
    // A 403 without GitHub's `x-ratelimit-remaining: 0` is a filter on the way.
    let srv_403 = MockServer::start("403 Forbidden", b"{}".to_vec());
    let checker_403 = CamoufoxReleaseCheck::with_url(&srv_403.url).unwrap();
    assert_eq!(checker_403.check().unwrap_err(), BrowserUpdateError::Blocked);

    let srv_404 = MockServer::start("404 Not Found", b"{}".to_vec());
    let checker_404 = CamoufoxReleaseCheck::with_url(&srv_404.url).unwrap();
    assert_eq!(checker_404.check().unwrap_err(), BrowserUpdateError::NotFound);

    let srv_bad = MockServer::start("200 OK", b"not json".to_vec());
    let checker_bad = CamoufoxReleaseCheck::with_url(&srv_bad.url).unwrap();
    assert_eq!(checker_bad.check().unwrap_err(), BrowserUpdateError::Malformed);

    // Closed loopback port classifies as Unreachable.
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = closed.local_addr().unwrap().port();
    drop(closed);
    let checker_closed =
        CamoufoxReleaseCheck::with_url(&format!("http://127.0.0.1:{port}/releases")).unwrap();
    assert_eq!(
        checker_closed.check().unwrap_err(),
        BrowserUpdateError::Unreachable
    );

    assert_eq!(
        classify_io_error(&std::io::Error::new(std::io::ErrorKind::TimedOut, "timed out")),
        BrowserUpdateError::TimedOut
    );
}

#[test]
fn rejects_responses_exceeding_512_kib_cap() {
    let oversized = vec![b' '; usize::try_from(MAX_RESPONSE_BYTES).unwrap() + 64];
    let srv = MockServer::start("200 OK", oversized);
    let checker = CamoufoxReleaseCheck::with_url(&srv.url).unwrap();
    assert_eq!(checker.check().unwrap_err(), BrowserUpdateError::Malformed);
}

#[test]
fn truncates_long_release_notes_cleanly_on_utf8_boundaries() {
    let long_body = "ё".repeat(MAX_RELEASE_NOTES_CHARS + 50);
    let payload = serde_json::json!([
        {
            "tag_name": "v159.0-beta.45",
            "body": long_body,
            "draft": false,
            "prerelease": true,
            "assets": [{ "name": "camoufox-159.0-beta.45-lin.arm64.zip" }]
        }
    ]);
    let release = parse_releases_json(&serde_json::to_vec(&payload).unwrap()).unwrap();
    assert!(release.release_notes.ends_with("\n…"));
    assert_eq!(release.release_notes.chars().count(), MAX_RELEASE_NOTES_CHARS + 2);
}

#[test]
fn rejects_non_https_remote_urls_and_userinfo() {
    assert_eq!(
        CamoufoxReleaseCheck::with_url("http://api.github.com/repos/daijro/camoufox/releases").unwrap_err(),
        BrowserUpdateError::Malformed
    );
    assert_eq!(
        CamoufoxReleaseCheck::with_url("https://user:pass@api.github.com/releases").unwrap_err(),
        BrowserUpdateError::Malformed
    );
    assert_eq!(
        CamoufoxReleaseCheck::with_url("ftp://api.github.com/releases").unwrap_err(),
        BrowserUpdateError::Malformed
    );
    assert!(CamoufoxReleaseCheck::with_url("https://api.github.com/repos/daijro/camoufox/releases").is_ok());
}

#[test]
fn parses_arm64_asset_metadata_and_rejects_untrusted_download_urls() {
    let sha = "a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2";
    let asset_name = format!("camoufox-159.0-beta.44-{GUEST_ASSET_SUFFIX}");
    let asset_url =
        format!("https://github.com/daijro/camoufox/releases/download/v159.0-beta.44/{asset_name}");
    let payload = serde_json::json!([
        {
            "tag_name": "v159.0-beta.44",
            "draft": false,
            "prerelease": true,
            "assets": [
                {
                    "name": asset_name,
                    "browser_download_url": asset_url,
                    "size": 312_000_000,
                    "digest": format!("sha256:{}", sha.to_ascii_uppercase())
                }
            ]
        }
    ]);
    let release = parse_releases_json(&serde_json::to_vec(&payload).unwrap()).unwrap();
    assert!(release.has_arm64_asset);
    assert_eq!(release.asset_name.as_deref(), Some(asset_name.as_str()));
    assert_eq!(release.asset_url.as_deref(), Some(asset_url.as_str()));
    assert_eq!(release.asset_bytes, Some(312_000_000));
    assert_eq!(release.asset_sha256.as_deref(), Some(sha));

    // Untrusted download host is discarded.
    let bad_host = serde_json::json!([
        {
            "tag_name": "v159.0-beta.44",
            "draft": false,
            "assets": [
                {
                    "name": asset_name,
                    "browser_download_url": "https://evil.example/camoufox.zip",
                    "size": 0
                }
            ]
        }
    ]);
    let release = parse_releases_json(&serde_json::to_vec(&bad_host).unwrap()).unwrap();
    assert_eq!(release.asset_url, None);
    assert_eq!(release.asset_bytes, None);
    assert_eq!(release.asset_sha256, None);

    // Malformed non-empty digest fails closed instead of silently disabling SHA-256 verification.
    for bad_digest in [
        "sha256:not-hex",
        "md5:0123456789abcdef0123456789abcdef",
        &format!(" sha256:{sha}"),
        &format!("sha256: {sha}"),
    ] {
        let bad = serde_json::json!([
            {
                "tag_name": "v159.0-beta.44",
                "draft": false,
                "assets": [
                    {
                        "name": asset_name,
                        "browser_download_url": asset_url,
                        "size": 312_000_000,
                        "digest": bad_digest
                    }
                ]
            }
        ]);
        assert_eq!(
            parse_releases_json(&serde_json::to_vec(&bad).unwrap()).unwrap_err(),
            BrowserUpdateError::Malformed,
            "malformed digest {bad_digest:?} must fail closed"
        );
    }
}
