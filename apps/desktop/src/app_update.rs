//! Desktop app update check, Ed25519-signed in-app download, and 1-click
//! atomic macOS bundle update (`Settings → General → About` & sidebar pill).
//!
//! Running `anclav-vmm` processes live independently of `anclav-desktop`, so
//! restarting to install an update leaves active machines running untouched.

use std::fs;
use std::process::Command;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use anclav_release::{
    APP_UPDATE_LATEST_BASE, AppUpdateError, AppUpdateInfo, AppUpdateManifest, BuiltIn, ReleaseError,
    check_app_update as fetch_app_update, download_verified_app_archive, fetch_signed_app_manifest,
    is_newer_version, validate_release_url,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::Shared;
use crate::app_update_install::{
    APP_UPDATE_EVENT, AppUpdateProgress, current_installable_app_bundle, spawn_replace_and_relaunch,
    stage_and_verify_app_bundle,
};
use crate::error::{Code, CommandError, CommandResult};
use crate::{app_log, off_main};

const PROGRESS_EVERY: Duration = Duration::from_millis(150);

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
    pub can_install: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub download_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

impl From<AppUpdateInfo> for AppUpdateView {
    fn from(info: AppUpdateInfo) -> Self {
        Self {
            current_version: info.current_version,
            latest_version: info.latest_version,
            update_available: info.update_available,
            release_url: info.release_url,
            published_at: info.published_at,
            can_install: false,
            download_bytes: None,
            notes: None,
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

fn map_release_error(err: &ReleaseError) -> CommandError {
    let why = match err {
        ReleaseError::NotPublished(_) => "notPublished",
        ReleaseError::Network(_) => "unreachable",
        ReleaseError::BadSignature
        | ReleaseError::NotPinned
        | ReleaseError::Malformed(_)
        | ReleaseError::Damaged(_)
        | ReleaseError::OtherVersion { .. }
        | ReleaseError::NoSpace { .. }
        | ReleaseError::Cancelled
        | ReleaseError::Io(_) => "malformed",
    };
    CommandError::new(Code::AppUpdate).with("why", why).detail(err)
}

fn fetch_manifest_with_builtin_key() -> Result<Option<AppUpdateManifest>, ReleaseError> {
    let built_in = BuiltIn::this_build();
    let Some(trust) = built_in.trust()? else {
        return Ok(None);
    };
    match fetch_signed_app_manifest(APP_UPDATE_LATEST_BASE, &trust.key) {
        Ok(manifest) => Ok(Some(manifest)),
        Err(ReleaseError::NotPublished(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

fn check_for_current(current: &str) -> CommandResult<AppUpdateView> {
    if let Ok(Some(manifest)) = fetch_manifest_with_builtin_key() {
        let update_available = is_newer_version(current, &manifest.version).unwrap_or(false);
        let download_bytes = manifest.current_platform_asset().map(|a| a.bytes);
        let can_install =
            update_available && download_bytes.is_some() && current_installable_app_bundle().is_some();
        return Ok(AppUpdateView {
            current_version: current.to_owned(),
            latest_version: manifest.version,
            update_available,
            release_url: manifest.release_url,
            published_at: manifest.published_at,
            can_install,
            download_bytes,
            notes: manifest.notes,
        });
    }
    let info = fetch_app_update(current).map_err(map_app_update_error)?;
    Ok(info.into())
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

fn emit_progress(app: &AppHandle, next: &AppUpdateProgress) {
    let _ = app.emit_to(crate::window::MAIN, APP_UPDATE_EVENT, next);
}

/// Checks GitHub Releases (signed `app-update.json` when published, falling
/// back to the GitHub Releases API) for a newer desktop app version.
#[tauri::command]
pub async fn check_app_update(app: AppHandle) -> CommandResult<AppUpdateView> {
    off_main::run(app, |_, _| check_for_current(env!("CARGO_PKG_VERSION"))).await
}

/// Returns the current in-app update download/install state.
#[tauri::command]
pub async fn app_update_status(app: AppHandle) -> CommandResult<AppUpdateProgress> {
    off_main::run(app, |_, shared| Ok(shared.app_updates.progress())).await
}

/// Downloads, Ed25519/SHA-256-verifies, and stages the latest signed `.app`
/// update in the background, streaming progress via [`APP_UPDATE_EVENT`].
#[tauri::command]
pub async fn download_app_update(app: AppHandle) -> CommandResult<()> {
    off_main::run(app, |app, shared| {
        if current_installable_app_bundle().is_none() {
            return Err(CommandError::new(Code::AppUpdate)
                .with("why", "malformed")
                .detail("this copy of anclav cannot be updated in place; download from GitHub"));
        }
        let manifest = fetch_manifest_with_builtin_key()
            .map_err(|e| map_release_error(&e))?
            .ok_or_else(|| map_app_update_error(AppUpdateError::NotPublished))?;
        let current = env!("CARGO_PKG_VERSION");
        if !is_newer_version(current, &manifest.version).unwrap_or(false) {
            return Ok(());
        }
        let asset = manifest
            .current_platform_asset()
            .cloned()
            .ok_or_else(|| map_app_update_error(AppUpdateError::NotPublished))?;
        let Some(cancel) = shared.app_updates.begin(manifest.version.clone(), asset.bytes) else {
            return Ok(());
        };
        let initial = shared.app_updates.progress();
        emit_progress(app, &initial);

        let cache_root = shared.core.layout.home().join("cache/app-update");
        let app_log_path = shared.core.layout.app_log();
        let worker_app = app.clone();
        std::thread::spawn(move || {
            let shared = worker_app.state::<Shared>();
            let version = manifest.version.clone();
            let archive_path = cache_root.join(&asset.file);
            let stage_dir = cache_root.join("staged").join(&version);
            let mut last_emit = Instant::now();

            let dl = download_verified_app_archive(
                &asset,
                &archive_path,
                &mut |done, total| {
                    if last_emit.elapsed() >= PROGRESS_EVERY || done >= total {
                        last_emit = Instant::now();
                        let p = AppUpdateProgress::Downloading {
                            version: version.clone(),
                            done,
                            total,
                        };
                        shared.app_updates.set_progress(p.clone());
                        emit_progress(&worker_app, &p);
                    }
                },
                &cancel,
            );
            if let Err(err) = dl {
                let terminal = if matches!(err, ReleaseError::Cancelled) || cancel.load(Ordering::Relaxed) {
                    AppUpdateProgress::Cancelled
                } else {
                    let _ = app_log::append(&app_log_path, "app-update", &err.to_string());
                    AppUpdateProgress::Failed {
                        version,
                        error: map_release_error(&err),
                    }
                };
                let final_state = shared.app_updates.finish_terminal(terminal);
                emit_progress(&worker_app, &final_state);
                return;
            }

            let verifying = AppUpdateProgress::Verifying {
                version: version.clone(),
            };
            shared.app_updates.set_progress(verifying.clone());
            emit_progress(&worker_app, &verifying);

            let staged = stage_and_verify_app_bundle(&archive_path, &stage_dir);
            let _ = fs::remove_file(&archive_path);
            match staged {
                Ok(staged_app) => {
                    let ready = shared.app_updates.finish_ready(version, staged_app);
                    emit_progress(&worker_app, &ready);
                }
                Err(error) => {
                    let _ = fs::remove_dir_all(&stage_dir);
                    let _ = app_log::append(&app_log_path, "app-update", &error.to_string());
                    let failed = shared
                        .app_updates
                        .finish_terminal(AppUpdateProgress::Failed { version, error });
                    emit_progress(&worker_app, &failed);
                }
            }
        });
        Ok(())
    })
    .await
}

/// Cancels an active in-app update download.
#[tauri::command]
pub async fn cancel_app_update(app: AppHandle) -> CommandResult<()> {
    off_main::run(app, |_, shared| {
        shared.app_updates.cancel();
        Ok(())
    })
    .await
}

/// Atomically installs the verified staged update and restarts `anclav.app`
/// without stopping running VMs.
#[tauri::command]
pub async fn install_app_update(app: AppHandle) -> CommandResult<()> {
    let target = off_main::run(app.clone(), |_, shared| {
        let staged = shared.app_updates.staged().ok_or_else(|| {
            CommandError::new(Code::AppUpdate)
                .with("why", "notPublished")
                .detail("no verified app update is staged")
        })?;
        let current_app = current_installable_app_bundle().ok_or_else(|| {
            CommandError::new(Code::AppUpdate)
                .with("why", "malformed")
                .detail("current app bundle is not writable")
        })?;
        spawn_replace_and_relaunch(&current_app, &staged.app_path)?;
        Ok(())
    })
    .await;
    target?;
    app.exit(0);
    Ok(())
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
}
