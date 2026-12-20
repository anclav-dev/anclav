//! Old guest images in Settings → Guest image: how many and what they take,
//! removing them on the person's ask, and on their own after an import and at
//! the app's start while the setting is on.

use serde::Serialize;
use tauri::Manager;
use crate::AppHandle;

use crate::Shared;
use crate::app_log;
use crate::core::Core;
use crate::error::CommandResult;
use crate::off_main;
use crate::settings::{AppSettingsView, view};

/// Images no machine and no profile needs any more.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OldImagesView {
    pub count: usize,
    pub bytes: u64,
    /// Removed after every import (and at the app's start).
    pub remove_on_import: bool,
}

pub fn old_images(core: &Core) -> CommandResult<OldImagesView> {
    let unused = core.image_service().unused()?;
    Ok(OldImagesView {
        count: unused.len(),
        bytes: unused.iter().map(|i| i.bytes).sum(),
        remove_on_import: core.settings()?.remove_old_images,
    })
}

/// Removes them when the person keeps that on; a failure goes to the app's
/// log (nothing the person asked for failed).
pub fn tidy(core: &Core) {
    let on = core.settings().map(|s| s.remove_old_images).unwrap_or(false);
    if on && let Err(e) = core.image_service().remove_unused() {
        let _ = app_log::append(&core.layout.app_log(), "remove old images", &e.to_string());
    }
}

/// [`tidy`] at the app's start, off the main thread: a large image takes a
/// moment to delete.
pub fn tidy_soon(app: AppHandle) {
    let _ = std::thread::Builder::new()
        .name("old images".into())
        .spawn(move || tidy(&app.state::<Shared>().core));
}

/// What the person's removal freed, with the settings as they are now.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Freed {
    pub bytes: u64,
    pub settings: AppSettingsView,
}

#[tauri::command]
pub async fn remove_old_images(app: AppHandle) -> CommandResult<Freed> {
    off_main::run(app, |_, shared| {
        let removed = shared.core.image_service().remove_unused()?;
        Ok(Freed {
            bytes: removed.bytes,
            settings: view(&shared.core)?,
        })
    })
    .await
}

#[tauri::command]
pub async fn set_remove_old_images(app: AppHandle, on: bool) -> CommandResult<AppSettingsView> {
    off_main::run(app, move |_, shared| {
        let core = &shared.core;
        core.settings.update(|s| s.remove_old_images = on)?;
        view(core)
    })
    .await
}
