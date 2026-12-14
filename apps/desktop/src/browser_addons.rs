//! Desktop commands for inspecting, fetching (Mozilla Add-ons or local `.xpi`),
//! installing, toggling and removing browser extensions. Raw `.xpi` bytes stay
//! in host memory under a short-lived token between preview and install so large
//! packages never cross the `WebView` IPC bridge.

use std::collections::VecDeque;
use std::io::Read as _;
use std::sync::{Mutex, PoisonError};

use anclav_app::{BrowserService, InspectedAddon};
use anclav_domain::{ADDON_BYTES_MAX, AddonError, AddonId};
use anclav_release::AmoFetcher;
use rand::Rng;
use serde::Serialize;
use tauri::AppHandle;

use crate::browser_settings::{BrowserSettingsView, view};
use crate::dialogs;
use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;
use crate::profiles::changed;

const MAX_PENDING: usize = 8;

/// Inspected `.xpi` packages waiting for the person to confirm install.
#[derive(Debug, Default)]
pub struct PendingAddons {
    entries: Mutex<VecDeque<(String, Vec<u8>)>>,
}

impl PendingAddons {
    fn insert(&self, token: String, bytes: Vec<u8>) {
        let mut queue = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        queue.retain(|(existing, _)| existing != &token);
        while queue.len() >= MAX_PENDING {
            queue.pop_front();
        }
        queue.push_back((token, bytes));
    }

    fn store(&self, bytes: Vec<u8>) -> String {
        let token = format!("{:016x}", rand::rng().random::<u64>());
        self.insert(token.clone(), bytes);
        token
    }

    fn take(&self, token: &str) -> Option<Vec<u8>> {
        let mut queue = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        let pos = queue.iter().position(|(k, _)| k == token)?;
        queue.remove(pos).map(|(_, bytes)| bytes)
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonPreviewView {
    pub token: String,
    pub id: String,
    pub name: String,
    pub version: String,
    pub permissions: Vec<String>,
    pub host_permissions: Vec<String>,
    pub size: u64,
}

fn preview_of(token: String, inspected: InspectedAddon) -> AddonPreviewView {
    AddonPreviewView {
        token,
        id: inspected.manifest.id.as_str().to_owned(),
        name: inspected.manifest.name,
        version: inspected.manifest.version,
        permissions: inspected.manifest.permissions,
        host_permissions: inspected.manifest.host_permissions,
        size: inspected.size,
    }
}

pub const fn cookie_error_why(e: &anclav_domain::CookieFileError) -> &'static str {
    match e {
        anclav_domain::CookieFileError::TooLarge => "tooLarge",
        anclav_domain::CookieFileError::TooMany => "tooMany",
        anclav_domain::CookieFileError::NotCookies => "notCookies",
    }
}

/// Maps domain [`AddonError`] to the page's `browserAddon` error code `why`.
pub const fn addon_error_why(e: &AddonError) -> &'static str {
    match e {
        AddonError::BadId => "badId",
        AddonError::TooMany => "tooMany",
        AddonError::TooLarge => "tooLarge",
        AddonError::Duplicate(_) => "duplicate",
        AddonError::NotFound(_) => "notFound",
        AddonError::BadManifest => "badManifest",
        AddonError::BadSource => "badSource",
        AddonError::UnsafeArchive => "unsafeArchive",
        AddonError::HashMismatch => "hashMismatch",
    }
}

/// Opens a native file dialog for a local `.xpi` package and previews its
/// `manifest.json` on the host. `None`: the person closed the panel.
#[tauri::command]
pub async fn pick_browser_addon(app: AppHandle, title: String) -> CommandResult<Option<AddonPreviewView>> {
    let Some(path) = dialogs::pick_file(&app, &title, &["xpi", "zip"]).await else {
        return Ok(None);
    };
    off_main::run(app, move |_, shared| {
        let file = std::fs::File::open(&path)?;
        let mut bytes = Vec::new();
        file.take(ADDON_BYTES_MAX as u64 + 1).read_to_end(&mut bytes)?;
        if bytes.len() > ADDON_BYTES_MAX {
            return Err(CommandError::new(Code::BrowserAddon).with("why", "tooLarge"));
        }
        let inspected = BrowserService::<
            anclav_store_fs::FsProfiles,
            crate::core::Runtime,
            anclav_store_fs::FsImages,
        >::inspect_addon_bytes(&bytes)?;
        let token = shared.pending_addons.store(bytes);
        Ok(Some(preview_of(token, inspected)))
    })
    .await
}

/// Downloads an extension from `addons.mozilla.org` (URL or slug) over HTTPS,
/// verifies its SHA-256, and previews its `manifest.json` on the host.
#[tauri::command]
pub async fn fetch_browser_addon(app: AppHandle, source: String) -> CommandResult<AddonPreviewView> {
    off_main::run(app, move |_, shared| {
        let fetcher = AmoFetcher::new();
        let (inspected, bytes) = BrowserService::<
            anclav_store_fs::FsProfiles,
            crate::core::Runtime,
            anclav_store_fs::FsImages,
        >::fetch_and_inspect_amo(&source, &fetcher)?;
        let token = shared.pending_addons.store(bytes);
        Ok(preview_of(token, inspected))
    })
    .await
}

/// Installs a previously previewed extension into the profile's guest machine,
/// optionally closing an open browser first when `close_browser_if_open` is true.
#[tauri::command]
pub async fn install_browser_addon(
    app: AppHandle,
    id: String,
    token: String,
    close_browser_if_open: Option<bool>,
) -> CommandResult<BrowserSettingsView> {
    off_main::run(app, move |app, shared| {
        let bytes = shared
            .pending_addons
            .take(&token)
            .ok_or_else(|| CommandError::new(Code::BrowserAddon).with("why", "notFound"))?;
        let core = &shared.core;
        let profile = core.profile(&id)?;
        let svc = core.browser_for(&profile);
        let result = svc.install_addon_with_close(
            &profile.id,
            &bytes,
            close_browser_if_open.unwrap_or(false),
            &mut rand::rng(),
        );
        if result.is_err() {
            // Keep the previewed package available if install was refused (e.g. browser open).
            shared.pending_addons.insert(token, bytes);
        }
        let (profile, _) = result?;
        changed(app, shared, &profile.id);
        view(shared, &profile.id)
    })
    .await
}

#[tauri::command]
pub async fn set_browser_addon_enabled(
    app: AppHandle,
    id: String,
    addon_id: String,
    enabled: bool,
) -> CommandResult<BrowserSettingsView> {
    off_main::run(app, move |app, shared| {
        let addon_id = AddonId::try_from(addon_id).map_err(anclav_app::AppError::Addon)?;
        let core = &shared.core;
        let profile = core.profile(&id)?;
        let profile = core.browser_for(&profile).set_addon_enabled(
            &profile.id,
            &addon_id,
            enabled,
            &mut rand::rng(),
        )?;
        changed(app, shared, &profile.id);
        view(shared, &profile.id)
    })
    .await
}

#[tauri::command]
pub async fn remove_browser_addon(
    app: AppHandle,
    id: String,
    addon_id: String,
    close_browser_if_open: Option<bool>,
) -> CommandResult<BrowserSettingsView> {
    off_main::run(app, move |app, shared| {
        let addon_id = AddonId::try_from(addon_id).map_err(anclav_app::AppError::Addon)?;
        let core = &shared.core;
        let profile = core.profile(&id)?;
        let profile = core.browser_for(&profile).remove_addon_with_close(
            &profile.id,
            &addon_id,
            close_browser_if_open.unwrap_or(false),
        )?;
        changed(app, shared, &profile.id);
        view(shared, &profile.id)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::{MAX_PENDING, PendingAddons};

    #[test]
    fn pending_addons_evicts_oldest_in_fifo_order() {
        let pending = PendingAddons::default();
        // Use reverse-lexicographical tokens so any key-ordered map would evict
        // the newest entry instead of the oldest.
        let tokens: Vec<String> = (0..MAX_PENDING + 2).map(|i| format!("{:02}", 99 - i)).collect();
        for token in &tokens {
            pending.insert(token.clone(), token.as_bytes().to_vec());
        }
        assert!(pending.take(&tokens[0]).is_none());
        assert!(pending.take(&tokens[1]).is_none());
        for token in tokens.iter().skip(2) {
            assert_eq!(pending.take(token), Some(token.as_bytes().to_vec()));
        }
    }

    #[test]
    fn pending_addons_retry_restore_respects_cap() {
        let pending = PendingAddons::default();
        for i in 0..MAX_PENDING {
            let token = format!("tok-{i}");
            pending.insert(token.clone(), token.into_bytes());
        }
        pending.insert("restored".to_owned(), vec![42]);
        assert!(pending.take("tok-0").is_none());
        assert_eq!(pending.take("restored"), Some(vec![42]));
        assert_eq!(pending.take("tok-1"), Some(b"tok-1".to_vec()));
    }
}
