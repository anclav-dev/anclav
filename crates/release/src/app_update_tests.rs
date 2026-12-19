use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::thread;

use crate::semver::{is_newer_version, parse_semver};

use super::*;

fn spawn_single_response(status: &str, extra_headers: &str, body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let status = status.to_owned();
    let extra_headers = extra_headers.to_owned();
    thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut req = [0u8; 2048];
            let _ = stream.read(&mut req);
            let resp = format!(
                "HTTP/1.1 {status}\r\n{extra_headers}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });
    format!("http://{addr}/repos/anclav-dev/anclav/releases/latest")
}

fn spawn_redirect_then_ok(body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    thread::spawn(move || {
        for hop in 0..2 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut req = [0u8; 2048];
            let _ = stream.read(&mut req);
            let resp = if hop == 0 {
                "HTTP/1.1 302 Found\r\nLocation: /repos/anclav-dev/anclav/releases/v0.2.0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_owned()
            } else {
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
            };
            let _ = stream.write_all(resp.as_bytes());
        }
    });
    format!("http://{addr}/repos/anclav-dev/anclav/releases/latest")
}

#[test]
fn semver_parsing_and_comparison_handles_stable_and_prerelease() {
    assert_eq!(parse_semver("0.1.0").unwrap(), parse_semver("v0.1.0").unwrap());
    assert_eq!(parse_semver("V1.2.3+build.42").unwrap().to_string(), "1.2.3");
    assert!(is_newer_version("0.1.0", "0.1.1").unwrap());
    assert!(is_newer_version("0.1.0", "v0.2.0").unwrap());
    assert!(is_newer_version("0.9.9", "1.0.0").unwrap());
    assert!(is_newer_version("0.2.0-rc.1", "0.2.0").unwrap());
    assert!(is_newer_version("0.2.0-beta.2", "0.2.0-beta.10").unwrap());

    assert!(!is_newer_version("0.1.0", "0.1.0").unwrap());
    assert!(!is_newer_version("0.2.0", "0.1.9").unwrap());
    assert!(!is_newer_version("0.2.0", "0.2.0-rc.1").unwrap());

    for bad in [
        "",
        "v1.2",
        "1.2.3.4",
        "01.2.3",
        "1.02.3",
        "1.2.3-",
        "1.2.3+",
        "1.2.3-rc..1",
        "abc",
        "1.2.3\n",
    ] {
        assert_eq!(parse_semver(bad), Err(AppUpdateError::Malformed), "bad={bad:?}");
    }
}

#[test]
fn release_url_allowlist_accepts_only_official_github_releases() {
    for valid in [
        "https://github.com/anclav-dev/anclav/releases/tag/v0.2.0",
        "https://github.com/anclav-dev/anclav/releases/tag/v0.2.0-rc.1+build.1",
    ] {
        assert_eq!(validate_release_url(valid).unwrap(), valid);
    }

    for bad in [
        "",
        "https://github.com/anclav-dev/anclav/releases/",
        "https://github.com/anclav-dev/anclav/releases/.",
        "https://github.com/anclav-dev/anclav/releases//tag/v1",
        "https://github.com/anclav-dev/anclav/releases/tag/v0.2.0/",
        "https://github.com/anclav-dev/anclav/releases/%2e%2e/issues",
        "https://github.com/anclav-dev/anclav/releases/.%2e/issues",
        "https://github.com/anclav-dev/anclav/releases/tag%2fv0.2.0",
        "https://github.com/anclav-dev/anclav/releases/@evil.com",
        "http://github.com/anclav-dev/anclav/releases/tag/v0.2.0",
        "https://github.com/evil/anclav/releases/tag/v0.2.0",
        "https://github.com:443/anclav-dev/anclav/releases/tag/v0.2.0",
        "https://github.com@evil.com/anclav-dev/anclav/releases/tag/v0.2.0",
        "https://evil.com/https://github.com/anclav-dev/anclav/releases/tag/v0.2.0",
        "https://anclav.sh/updates/macos/aarch64/app-update.json",
        "https://anclav.sh/releases/tag/v0.2.0",
        "https://github.com/anclav-dev/anclav/releases/../issues/1",
        "https://github.com/anclav-dev/anclav/releases/tag/v0.2.0?redirect=evil",
        "https://github.com/anclav-dev/anclav/releases/tag/v0.2.0#frag",
        "https://github.com/anclav-dev/anclav/releases/tag/v0.2.0\\evil",
        "javascript:alert(1)",
        "file:///etc/passwd",
    ] {
        assert_eq!(
            validate_release_url(bad),
            Err(AppUpdateError::Malformed),
            "expected rejection for {bad:?}"
        );
    }
}

#[test]
fn redirect_allowlist_rejects_disallowed_hosts_and_follows_safe_hops() {
    let evil_redirect = spawn_single_response("302 Found", "Location: https://evil.example/latest\r\n", "");
    assert_eq!(
        check_app_update_at(&evil_redirect, "0.1.0"),
        Err(AppUpdateError::Malformed)
    );

    let proto_relative = spawn_single_response("302 Found", "Location: //evil.example/latest\r\n", "");
    assert_eq!(
        check_app_update_at(&proto_relative, "0.1.0"),
        Err(AppUpdateError::Malformed)
    );

    let userinfo_redirect = spawn_single_response(
        "302 Found",
        "Location: https://api.github.com@evil.example/latest\r\n",
        "",
    );
    assert_eq!(
        check_app_update_at(&userinfo_redirect, "0.1.0"),
        Err(AppUpdateError::Malformed)
    );

    let ok_redirect = spawn_redirect_then_ok(
        r#"{"tag_name":"v0.2.0","html_url":"https://github.com/anclav-dev/anclav/releases/tag/v0.2.0","draft":false}"#,
    );
    let info = check_app_update_at(&ok_redirect, "0.1.0").unwrap();
    assert!(info.update_available);
    assert_eq!(info.latest_version, "0.2.0");

    // Production allowlist permits anclav.sh + GitHub API hosts, strictly rejecting loopback and unknown hosts.
    assert!(validate_api_url(&app_update_proxy_url(), false).is_ok());
    assert!(
        validate_api_url(
            "https://api.github.com/repos/anclav-dev/anclav/releases/latest",
            false
        )
        .is_ok()
    );
    assert!(validate_api_url("https://github.com/anclav-dev/anclav/releases/latest", false).is_ok());
    assert_eq!(
        validate_api_url("http://127.0.0.1:8080/latest", false).err(),
        Some(AppUpdateError::Malformed)
    );
    assert_eq!(
        validate_api_url("https://evil.example/latest", false).err(),
        Some(AppUpdateError::Malformed)
    );
}

#[test]
fn check_app_update_reports_available_up_to_date_and_errors() {
    let newer_url = spawn_single_response(
        "200 OK",
        "",
        r#"{"tag_name":"v0.2.0","html_url":"https://github.com/anclav-dev/anclav/releases/tag/v0.2.0","published_at":"2026-12-13T00:00:00Z","draft":false}"#,
    );
    let info = check_app_update_at(&newer_url, "0.1.0").unwrap();
    assert_eq!(info.current_version, "0.1.0");
    assert_eq!(info.latest_version, "0.2.0");
    assert!(info.update_available);
    assert_eq!(
        info.release_url,
        "https://github.com/anclav-dev/anclav/releases/tag/v0.2.0"
    );
    assert_eq!(info.published_at.as_deref(), Some("2026-12-13T00:00:00Z"));

    let same_url = spawn_single_response(
        "200 OK",
        "",
        r#"{"tag_name":"v0.1.0","html_url":"https://github.com/anclav-dev/anclav/releases/tag/v0.1.0","draft":false}"#,
    );
    let up_to_date = check_app_update_at(&same_url, "0.1.0").unwrap();
    assert!(!up_to_date.update_available);
    assert_eq!(up_to_date.latest_version, "0.1.0");

    let forged_url = spawn_single_response(
        "200 OK",
        "",
        r#"{"tag_name":"v0.9.0","html_url":"https://evil.example/releases/v0.9.0","draft":false}"#,
    );
    assert_eq!(
        check_app_update_at(&forged_url, "0.1.0"),
        Err(AppUpdateError::Malformed)
    );

    let not_found_url = spawn_single_response("404 Not Found", "", r#"{"message":"Not Found"}"#);
    assert_eq!(
        check_app_update_at(&not_found_url, "0.1.0"),
        Err(AppUpdateError::NotPublished)
    );

    let rate_limit_url = spawn_single_response(
        "403 Forbidden",
        "x-ratelimit-remaining: 0\r\n",
        r#"{"message":"API rate limit exceeded"}"#,
    );
    assert_eq!(
        check_app_update_at(&rate_limit_url, "0.1.0"),
        Err(AppUpdateError::RateLimited)
    );
    // A 403 without GitHub's rate-limit word is the network's filter, not GitHub.
    let filtered_url = spawn_single_response("403 Forbidden", "", "<html>Blocked by policy</html>");
    assert_eq!(
        check_app_update_at(&filtered_url, "0.1.0"),
        Err(AppUpdateError::Blocked)
    );

    let draft_url = spawn_single_response(
        "200 OK",
        "",
        r#"{"tag_name":"v0.3.0","html_url":"https://github.com/anclav-dev/anclav/releases/tag/v0.3.0","draft":true}"#,
    );
    assert_eq!(
        check_app_update_at(&draft_url, "0.1.0"),
        Err(AppUpdateError::NotPublished)
    );

    let bad_json_url = spawn_single_response("200 OK", "", "not json");
    assert_eq!(
        check_app_update_at(&bad_json_url, "0.1.0"),
        Err(AppUpdateError::Malformed)
    );
}

#[test]
fn proxy_url_app_update_manifest_schema_and_fallback_work() {
    assert_eq!(
        app_update_proxy_url(),
        format!(
            "https://anclav.sh/updates/{}/{}/app-update.json",
            std::env::consts::OS,
            std::env::consts::ARCH
        )
    );

    // Parses app-update.json schema (version, releaseUrl, publishedAt).
    let proxy_manifest_url = spawn_single_response(
        "200 OK",
        "",
        r#"{"format":1,"version":"0.4.0","publishedAt":"2026-12-18T10:00:00Z","releaseUrl":"https://github.com/anclav-dev/anclav/releases/tag/v0.4.0"}"#,
    );
    let info = check_app_update_at(&proxy_manifest_url, "0.3.9").unwrap();
    assert_eq!(info.current_version, "0.3.9");
    assert_eq!(info.latest_version, "0.4.0");
    assert!(info.update_available);
    assert_eq!(
        info.release_url,
        "https://github.com/anclav-dev/anclav/releases/tag/v0.4.0"
    );
    assert_eq!(info.published_at.as_deref(), Some("2026-12-18T10:00:00Z"));

    // Rejects anclav.sh as clickable releaseUrl even inside app-update.json.
    let bad_release_url = spawn_single_response(
        "200 OK",
        "",
        r#"{"format":1,"version":"0.4.0","releaseUrl":"https://anclav.sh/releases/tag/v0.4.0"}"#,
    );
    assert_eq!(
        check_app_update_at(&bad_release_url, "0.3.9"),
        Err(AppUpdateError::Malformed)
    );

    // Falls back from failed primary (502) to secondary GitHub Releases JSON.
    let failed_primary = spawn_single_response("502 Bad Gateway", "", "upstream error");
    let github_fallback = spawn_single_response(
        "200 OK",
        "",
        r#"{"tag_name":"v0.4.1","html_url":"https://github.com/anclav-dev/anclav/releases/tag/v0.4.1","published_at":"2026-12-18T12:00:00Z","draft":false}"#,
    );
    let fallback_info =
        check_app_update_with_fallback_at(&failed_primary, &github_fallback, "0.3.9").unwrap();
    assert_eq!(fallback_info.latest_version, "0.4.1");
    assert!(fallback_info.update_available);
    assert_eq!(
        fallback_info.release_url,
        "https://github.com/anclav-dev/anclav/releases/tag/v0.4.1"
    );
}
