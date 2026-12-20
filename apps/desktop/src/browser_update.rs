//! Upstream Camoufox browser release checking and 1-click download/install
//! straight from GitHub Releases (never through a profile's exit).
//! Downloads run one at a time on a background thread and emit
//! `browser-update-progress` events until completion, cancellation, or error.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use anclav_app::{BrowserUpdateError, BrowserUpdateReport, BrowserUpdateService};
use anclav_release::CamoufoxReleaseCheck;
use serde::Serialize;
use tauri::{Emitter, Manager};
use crate::AppHandle;

use crate::Shared;
use crate::error::{CommandError, CommandResult};
use crate::off_main;

#[path = "browser_update_run.rs"]
mod run;

/// Event emitted while downloading and installing a Camoufox browser update.
pub const BROWSER_UPDATE_PROGRESS_EVENT: &str = "browser-update-progress";

/// Camoufox update check result handed to the Settings page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[allow(
    clippy::struct_excessive_bools,
    reason = "flat JSON IPC view matching the Settings API contract"
)]
pub struct BrowserUpdateView {
    pub current_tag: String,
    pub latest_tag: String,
    pub update_available: bool,
    pub release_name: Option<String>,
    pub published_at: Option<String>,
    pub release_notes: String,
    pub prerelease: bool,
    pub has_arm64_asset: bool,
    pub asset_bytes: Option<u64>,
    pub browser_installed_in_image: bool,
    pub override_installed: bool,
    pub override_tag: Option<String>,
}

impl From<BrowserUpdateReport> for BrowserUpdateView {
    fn from(r: BrowserUpdateReport) -> Self {
        Self {
            current_tag: r.current_tag,
            latest_tag: r.latest.tag_name,
            update_available: r.update_available,
            release_name: r.latest.name,
            published_at: r.latest.published_at,
            release_notes: r.latest.release_notes,
            prerelease: r.latest.prerelease,
            has_arm64_asset: r.latest.has_arm64_asset && r.latest.asset_url.is_some(),
            asset_bytes: r.latest.asset_bytes,
            browser_installed_in_image: r.browser_installed_in_image,
            override_installed: r.override_installed,
            override_tag: r.override_tag,
        }
    }
}

/// Live or terminal progress of a Camoufox browser update download.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum BrowserUpdateProgress {
    #[serde(rename_all = "camelCase")]
    Running { tag: String, done: u64, total: u64 },
    #[serde(rename_all = "camelCase")]
    Done { tag: String, done: u64, total: u64 },
    #[serde(rename_all = "camelCase")]
    Failed {
        tag: String,
        done: u64,
        total: u64,
        error: CommandError,
    },
    #[serde(rename_all = "camelCase")]
    Cancelled { tag: String, done: u64, total: u64 },
}

#[derive(Debug)]
struct ActiveUpdate {
    cancel: Arc<AtomicBool>,
    progress: Option<BrowserUpdateProgress>,
}

/// Single-flight deduplication and live progress state for Camoufox downloads.
#[derive(Debug, Default)]
pub struct BrowserUpdates {
    active: Mutex<Option<ActiveUpdate>>,
}

impl BrowserUpdates {
    /// Reserves the single download slot, initializes live `Running` progress
    /// immediately (so there is never a gap while release metadata resolves),
    /// and invokes `emit` while holding the mutex.
    pub(crate) fn start_with(
        &self,
        expected_tag: Option<&str>,
        emit: impl FnOnce(&BrowserUpdateProgress),
    ) -> Option<(Arc<AtomicBool>, String)> {
        let mut active = self.active.lock().unwrap_or_else(PoisonError::into_inner);
        if active.is_some() {
            return None;
        }
        let tag = expected_tag
            .map(str::trim)
            .filter(|t| anclav_app::is_valid_camoufox_tag(t))
            .map(str::to_owned)
            .unwrap_or_default();
        let initial = BrowserUpdateProgress::Running {
            tag: tag.clone(),
            done: 0,
            total: 0,
        };
        let cancel = Arc::new(AtomicBool::new(false));
        *active = Some(ActiveUpdate {
            cancel: Arc::clone(&cancel),
            progress: Some(initial.clone()),
        });
        emit(&initial);
        Some((cancel, tag))
    }

    fn start(&self, app: &AppHandle, expected_tag: Option<&str>) -> Option<(Arc<AtomicBool>, String)> {
        self.start_with(expected_tag, |ev| {
            let _ = app.emit_to(crate::window::MAIN, BROWSER_UPDATE_PROGRESS_EVENT, ev);
        })
    }

    pub(crate) fn running(&self) -> Option<BrowserUpdateProgress> {
        self.active
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .and_then(|a| a.progress.clone())
    }

    pub(crate) fn cancel(&self) {
        if let Some(active) = self
            .active
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
        {
            active.cancel.store(true, Ordering::Relaxed);
        }
    }

    pub(crate) fn clear(&self) {
        *self.active.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    pub(crate) fn tell_with(&self, event: BrowserUpdateProgress, emit: impl FnOnce(&BrowserUpdateProgress)) {
        let mut active = self.active.lock().unwrap_or_else(PoisonError::into_inner);
        match &event {
            BrowserUpdateProgress::Running { .. } => {
                if let Some(run) = active.as_mut() {
                    run.progress = Some(event.clone());
                }
            }
            _ => {
                *active = None;
            }
        }
        emit(&event);
    }

    pub(crate) fn tell(&self, app: &AppHandle, event: BrowserUpdateProgress) {
        self.tell_with(event, |ev| {
            let _ = app.emit_to(crate::window::MAIN, BROWSER_UPDATE_PROGRESS_EVENT, ev);
        });
    }
}

struct ClearOnDrop<'a> {
    updates: &'a BrowserUpdates,
    armed: bool,
}

impl Drop for ClearOnDrop<'_> {
    fn drop(&mut self) {
        if self.armed {
            self.updates.clear();
        }
    }
}

/// Maps [`BrowserUpdateError`] to the page's `browserUpdate` error `why` parameter.
pub const fn update_error_why(err: BrowserUpdateError) -> &'static str {
    match err {
        BrowserUpdateError::RateLimited => "rateLimited",
        BrowserUpdateError::Blocked => "blockedByNetwork",
        BrowserUpdateError::UntrustedCertificate => "untrustedCertificate",
        BrowserUpdateError::AutomaticProxy => "automaticProxy",
        BrowserUpdateError::NotFound => "notFound",
        BrowserUpdateError::TimedOut => "timedOut",
        BrowserUpdateError::Unreachable => "unreachable",
        BrowserUpdateError::Malformed => "malformed",
        BrowserUpdateError::NoArm64Asset => "noArm64Asset",
        BrowserUpdateError::TooLarge => "tooLarge",
        BrowserUpdateError::ChecksumMismatch => "checksumMismatch",
        BrowserUpdateError::InvalidArchive => "invalidArchive",
        BrowserUpdateError::Cancelled => "cancelled",
    }
}

/// Queries GitHub Releases for the latest Camoufox build and compares it with
/// the installed override or guest image browser version.
#[tauri::command]
pub async fn check_browser_update(app: AppHandle) -> CommandResult<BrowserUpdateView> {
    off_main::run(app, |_, shared| {
        let releases = CamoufoxReleaseCheck::new();
        let report = BrowserUpdateService {
            releases: &releases,
            images: &shared.core.images,
        }
        .check()?;
        Ok(report.into())
    })
    .await
}

/// Starts downloading and installing the latest arm64 Camoufox release unless
/// a download is already running. Emits an initial `Running` progress event
/// immediately so the UI transitions without waiting for GitHub metadata.
#[tauri::command]
pub async fn download_browser_update(app: AppHandle, expected_tag: Option<String>) -> CommandResult<()> {
    off_main::run(app, move |app, shared| {
        let Some((cancel, initial_tag)) = shared.browser_updates.start(app, expected_tag.as_deref()) else {
            return Ok(());
        };
        let app_handle = app.clone();
        let thread_tag = initial_tag.clone();
        let spawned = std::thread::Builder::new()
            .name("browser update".into())
            .spawn(move || {
                let shared = app_handle.state::<Shared>();
                let mut guard = ClearOnDrop {
                    updates: &shared.browser_updates,
                    armed: true,
                };
                let end = run::run_download(&app_handle, &shared, &thread_tag, &cancel);
                guard.armed = false;
                shared.browser_updates.tell(&app_handle, end);
            });
        if let Err(e) = spawned {
            let err = CommandError::from(e);
            shared.browser_updates.tell(
                app,
                BrowserUpdateProgress::Failed {
                    tag: initial_tag,
                    done: 0,
                    total: 0,
                    error: err.clone(),
                },
            );
            return Err(err);
        }
        Ok(())
    })
    .await
}

/// Requests cooperative cancellation of an active Camoufox download.
#[tauri::command]
pub fn cancel_browser_update(app: AppHandle) {
    app.state::<Shared>().browser_updates.cancel();
}

/// Returns the active Camoufox download progress, or `None` when idle.
#[tauri::command]
pub fn browser_update_status(app: AppHandle) -> Option<BrowserUpdateProgress> {
    app.state::<Shared>().browser_updates.running()
}

#[cfg(test)]
#[path = "browser_update_tests.rs"]
mod tests;
