//! Background runner for 1-click Camoufox browser updates: checks the latest
//! release cooperatively (honouring cancel even while GitHub metadata is in
//! flight), streams the verified archive into staging, packs the override ISO,
//! and publishes updated machine status so running VMs reflect the new browser.

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use anclav_app::{AppError, BrowserUpdateError, CamoufoxRelease};
use anclav_release::{CamoufoxDownloader, CamoufoxReleaseCheck};
use tauri::AppHandle;

use super::BrowserUpdateProgress;
use crate::Shared;
use crate::app_log;
use crate::core::Core;
use crate::error::{Code, CommandError};
use crate::profile_rows::Scope;

const PROGRESS_EVERY: Duration = Duration::from_millis(200);
const CANCEL_POLL_EVERY: Duration = Duration::from_millis(100);

fn fail_progress(
    core: &Core,
    tag: String,
    done: u64,
    total: u64,
    error: CommandError,
) -> BrowserUpdateProgress {
    if error.code == Code::Failed {
        let _ = app_log::append(
            &core.layout.app_log(),
            "download Camoufox update",
            &error.to_string(),
        );
    }
    BrowserUpdateProgress::Failed {
        tag,
        done,
        total,
        error,
    }
}

fn update_err(e: BrowserUpdateError) -> CommandError {
    CommandError::from(AppError::BrowserUpdate(e))
}

/// Runs the blocking GitHub Releases check while polling `cancel` so clicking
/// Cancel during the initial metadata fetch ends promptly instead of waiting
/// out the HTTP timeout.
pub(super) fn check_release_cancellable<F>(
    cancel: &AtomicBool,
    check: F,
) -> Result<CamoufoxRelease, BrowserUpdateError>
where
    F: FnOnce() -> Result<CamoufoxRelease, BrowserUpdateError> + Send + 'static,
{
    if cancel.load(Ordering::Relaxed) {
        return Err(BrowserUpdateError::Cancelled);
    }
    let (tx, rx) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("browser update check".into())
        .spawn(move || {
            let _ = tx.send(check());
        });
    if spawned.is_err() {
        return Err(BrowserUpdateError::Unreachable);
    }
    loop {
        match rx.recv_timeout(CANCEL_POLL_EVERY) {
            Ok(result) => {
                return if cancel.load(Ordering::Relaxed) {
                    Err(BrowserUpdateError::Cancelled)
                } else {
                    result
                };
            }
            Err(RecvTimeoutError::Timeout) => {
                if cancel.load(Ordering::Relaxed) {
                    return Err(BrowserUpdateError::Cancelled);
                }
            }
            Err(RecvTimeoutError::Disconnected) => return Err(BrowserUpdateError::Unreachable),
        }
    }
}

pub(super) fn run_download(
    app: &AppHandle,
    shared: &Shared,
    initial_tag: &str,
    cancel: &AtomicBool,
) -> BrowserUpdateProgress {
    let core = &shared.core;
    let release = match check_release_cancellable(cancel, || CamoufoxReleaseCheck::new().check()) {
        Ok(r) => r,
        Err(BrowserUpdateError::Cancelled) => {
            return BrowserUpdateProgress::Cancelled {
                tag: initial_tag.to_owned(),
                done: 0,
                total: 0,
            };
        }
        Err(e) => return fail_progress(core, initial_tag.to_owned(), 0, 0, update_err(e)),
    };
    let tag = release.tag_name.clone();
    let initial_total = release.asset_bytes.unwrap_or(0);
    if cancel.load(Ordering::Relaxed) {
        return BrowserUpdateProgress::Cancelled {
            tag,
            done: 0,
            total: initial_total,
        };
    }
    if !anclav_app::is_valid_camoufox_tag(&tag) {
        return fail_progress(
            core,
            String::new(),
            0,
            0,
            update_err(BrowserUpdateError::Malformed),
        );
    }
    if !release.has_arm64_asset || release.asset_url.is_none() {
        return fail_progress(
            core,
            tag,
            0,
            initial_total,
            update_err(BrowserUpdateError::NoArm64Asset),
        );
    }
    shared.browser_updates.tell(
        app,
        BrowserUpdateProgress::Running {
            tag: tag.clone(),
            done: 0,
            total: initial_total,
        },
    );
    let staged = match anclav_store_fs::browser_override_staging_zip(&core.layout) {
        Ok(path) => path,
        Err(e) => return fail_progress(core, tag, 0, initial_total, CommandError::failed(e)),
    };
    download_and_install(app, shared, &release, &staged, initial_total, cancel)
}

fn download_and_install(
    app: &AppHandle,
    shared: &Shared,
    release: &CamoufoxRelease,
    staged: &Path,
    initial_total: u64,
    cancel: &AtomicBool,
) -> BrowserUpdateProgress {
    let core = &shared.core;
    let tag = release.tag_name.clone();
    let (mut last_done, mut last_total) = (0u64, initial_total);
    let mut told = Instant::now()
        .checked_sub(PROGRESS_EVERY)
        .unwrap_or_else(Instant::now);
    let downloaded = CamoufoxDownloader::new().download(
        release,
        staged,
        &mut |done, total| {
            (last_done, last_total) = (done, total);
            if told.elapsed() >= PROGRESS_EVERY || (total > 0 && done >= total) {
                told = Instant::now();
                shared.browser_updates.tell(
                    app,
                    BrowserUpdateProgress::Running {
                        tag: tag.clone(),
                        done,
                        total,
                    },
                );
            }
        },
        cancel,
    );
    let downloaded = match downloaded {
        Ok(d) => d,
        Err(BrowserUpdateError::Cancelled) => {
            let _ = fs::remove_file(staged);
            return BrowserUpdateProgress::Cancelled {
                tag,
                done: last_done,
                total: last_total,
            };
        }
        Err(e) => {
            let _ = fs::remove_file(staged);
            return fail_progress(core, tag, last_done, last_total, update_err(e));
        }
    };
    match anclav_store_fs::install_browser_override(
        &core.layout,
        staged,
        &downloaded.tag,
        &downloaded.sha256,
        downloaded.bytes,
    ) {
        Ok(_) => {
            // Running VMs with the browser enabled now have a newer Camoufox
            // override waiting for their next boot: publish immediately.
            shared.machines.publish(app, &shared.core, &Scope::All);
            BrowserUpdateProgress::Done {
                tag: downloaded.tag,
                done: downloaded.bytes,
                total: downloaded.bytes,
            }
        }
        Err(e) => {
            let _ = fs::remove_file(staged);
            fail_progress(
                core,
                tag,
                downloaded.bytes,
                downloaded.bytes,
                CommandError::failed(e),
            )
        }
    }
}
