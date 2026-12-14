//! Strictly opt-in, read-only desktop app update check (`Settings → General → About`).
//!
//! Never runs at startup and never downloads or executes anything: only queries
//! GitHub Releases when the user explicitly clicks "Check for updates", and
//! only opens allowlist-validated `https://github.com/anclav-dev/anclav/releases/...`
//! URLs in the system browser.

use std::process::Command;

use anclav_release::{
    AppUpdateError, AppUpdateInfo, check_app_update as fetch_app_update, validate_release_url,
};
use serde::Serialize;
use tauri::AppHandle;

use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;

/// Result of checking GitHub Releases for a newer desktop app version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateView {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published_at: Option<String>,
}

impl From<AppUpdateInfo> for AppUpdateView {
    fn from(info: AppUpdateInfo) -> Self {
        Self {
            current_version: info.current_version,
            latest_version: info.latest_version,
            update_available: info.update_available,
            release_url: info.release_url,
            published_at: info.published_at,
        }
    }
}

/// Maps [`AppUpdateError`] to the page's `appUpdate` error `why` parameter.
pub const fn app_update_error_why(err: AppUpdateError) -> &'static str {
    match err {
        AppUpdateError::NotPublished => "notPublished",
        AppUpdateError::RateLimited => "rateLimited",
        AppUpdateError::TimedOut => "timedOut",
        AppUpdateError::Unreachable => "unreachable",
        AppUpdateError::Malformed => "malformed",
    }
}

fn map_app_update_error(err: AppUpdateError) -> CommandError {
    CommandError::new(Code::AppUpdate)
        .with("why", app_update_error_why(err))
        .detail(err)
}

fn open_verified_release_url(raw_url: &str) -> CommandResult<()> {
    let url = validate_release_url(raw_url).map_err(map_app_update_error)?;
    #[cfg(target_os = "macos")]
    let status = Command::new("/usr/bin/open").arg("--").arg(&url).status()?;
    #[cfg(not(target_os = "macos"))]
    let status = Command::new("xdg-open").arg(&url).status()?;
    if !status.success() {
        return Err(CommandError::failed(format!("failed to open {url}")));
    }
    Ok(())
}

/// Checks GitHub Releases for the latest published `anclav` desktop release.
#[tauri::command]
pub async fn check_app_update(app: AppHandle) -> CommandResult<AppUpdateView> {
    off_main::run(app, |_, _| {
        let info = fetch_app_update(env!("CARGO_PKG_VERSION")).map_err(map_app_update_error)?;
        Ok(info.into())
    })
    .await
}

/// Opens an allowlist-validated `anclav` GitHub Release URL in the host browser.
#[tauri::command]
pub async fn open_app_release_url(app: AppHandle, url: String) -> CommandResult<()> {
    off_main::run(app, move |_, _| open_verified_release_url(&url)).await
}

#[cfg(test)]
mod tests {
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
}
