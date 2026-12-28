//! Unit and regression tests for `app_update.rs`.

use super::*;

#[test]
fn app_update_view_serializes_in_camel_case_and_maps_all_errors() {
    let view = AppUpdateView::from(AppUpdateInfo {
        current_version: "0.1.0".into(),
        latest_version: "0.2.0".into(),
        update_available: true,
        release_url: "https://github.com/anclav-dev/anclav/releases/tag/v0.2.0".into(),
        published_at: Some("2026-12-13T00:00:00Z".into()),
    });
    let json = serde_json::to_value(&view).unwrap();
    assert_eq!(json["currentVersion"], "0.1.0");
    assert_eq!(json["latestVersion"], "0.2.0");
    assert_eq!(json["updateAvailable"], true);
    assert_eq!(json["canInstall"], false);
    assert_eq!(
        json["releaseUrl"],
        "https://github.com/anclav-dev/anclav/releases/tag/v0.2.0"
    );
    assert_eq!(json["publishedAt"], "2026-12-13T00:00:00Z");

    for (err, expected) in [
        (AppUpdateError::NotPublished, "notPublished"),
        (AppUpdateError::RateLimited, "rateLimited"),
        (AppUpdateError::TimedOut, "timedOut"),
        (AppUpdateError::Unreachable, "unreachable"),
        (AppUpdateError::Malformed, "malformed"),
    ] {
        let cmd = map_app_update_error(err);
        assert_eq!(cmd.code, Code::AppUpdate);
        assert_eq!(cmd.params.get("why").map(String::as_str), Some(expected));
    }
}

#[test]
fn open_verified_release_url_rejects_non_allowlisted_urls_without_spawning() {
    let err = open_verified_release_url("https://evil.example/releases/tag/v1.0.0").unwrap_err();
    assert_eq!(err.code, Code::AppUpdate);
    assert_eq!(err.params.get("why").map(String::as_str), Some("malformed"));
}

#[test]
fn github_repo_url_is_pinned_and_rejected_by_release_url_allowlist() {
    assert_eq!(GITHUB_REPO_URL, "https://github.com/anclav-dev/anclav");
    let err = open_verified_release_url(GITHUB_REPO_URL).unwrap_err();
    assert_eq!(err.code, Code::AppUpdate);
    assert_eq!(err.params.get("why").map(String::as_str), Some("malformed"));
}

#[test]
fn update_check_rejects_bad_signature_and_malformed_without_github_fallback() {
    let mut fallback_called = false;
    let bad_sig = resolve_update_check("0.2.0", Err(ReleaseError::BadSignature), |_| {
        fallback_called = true;
        Err(AppUpdateError::NotPublished)
    })
    .unwrap_err();
    assert!(
        !fallback_called,
        "BadSignature must never fall back to GitHub API"
    );
    assert_eq!(bad_sig.code, Code::AppUpdate);
    assert_eq!(bad_sig.params.get("why").map(String::as_str), Some("malformed"));

    let malformed = resolve_update_check(
        "0.2.0",
        Err(ReleaseError::Malformed("corrupt manifest".into())),
        |_| {
            fallback_called = true;
            Err(AppUpdateError::NotPublished)
        },
    )
    .unwrap_err();
    assert!(!fallback_called, "Malformed must never fall back to GitHub API");
    assert_eq!(malformed.code, Code::AppUpdate);
    assert_eq!(malformed.params.get("why").map(String::as_str), Some("malformed"));

    let view = resolve_update_check("0.2.0", Ok(None), |cur| {
        fallback_called = true;
        Ok(AppUpdateInfo {
            current_version: cur.to_owned(),
            latest_version: "0.3.0".into(),
            update_available: true,
            release_url: "https://github.com/anclav-dev/anclav/releases/tag/v0.3.0".into(),
            published_at: None,
        })
    })
    .unwrap();
    assert!(fallback_called, "Ok(None) must fall back to GitHub API");
    assert_eq!(view.latest_version, "0.3.0");
    assert!(view.update_available);
}

#[test]
fn update_proxy_base_reports_windows_for_wsl_headless_daemon() {
    let base = update_proxy_base();
    if cfg!(feature = "headless-daemon") {
        assert_eq!(
            base,
            format!("https://anclav.sh/updates/windows/{}", std::env::consts::ARCH)
        );
    } else {
        assert_eq!(
            base,
            format!(
                "https://anclav.sh/updates/{}/{}",
                crate::telemetry::telemetry_os(),
                std::env::consts::ARCH
            )
        );
    }
}

#[cfg(feature = "headless-daemon")]
#[test]
fn headless_daemon_update_check_omits_linux_download_bytes() {
    let asset = anclav_release::AppUpdateAsset {
        file: "anclav.AppImage".into(),
        url: "https://github.com/anclav-dev/anclav/releases/download/v0.4.0/anclav.AppImage".into(),
        bytes: 85_000_000,
        sha256: "0".repeat(64),
    };
    let manifest = AppUpdateManifest {
        format: 1,
        version: "0.4.0".into(),
        published_at: None,
        notes: None,
        release_url: "https://github.com/anclav-dev/anclav/releases/tag/v0.4.0".into(),
        macos_arm64: asset.clone(),
        linux_x86_64: Some(asset.clone()),
        linux_arm64: Some(asset),
    };
    let view = resolve_update_check("0.3.9", Ok(Some(manifest)), |_| {
        Err(AppUpdateError::NotPublished)
    })
    .unwrap();
    assert!(view.update_available);
    assert_eq!(view.download_bytes, None);
    assert!(!view.can_install);
}
