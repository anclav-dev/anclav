//! Desktop IPC commands for previewed cookie import and live rich export
//! (cookies + browser & device snapshot). Raw cookie values remain in host
//! memory behind profile-scoped, short-lived opaque tokens and never cross the
//! IPC bridge to the `WebView`.

use std::io::Read as _;
use std::time::Duration;

use anclav_app::{BrowserService, BrowserStatus, MachineRuntime, RuntimeStatus};
use anclav_domain::{
    BrowserDeviceSnapshot, COOKIE_BYTES_MAX, CookieDomainCount, CookieExportFormat, CookieFileError,
    CookieImportFormat, ImportedFingerprint, format_device_snapshot_json,
};
use serde::Serialize;
use tauri::AppHandle;

#[path = "browser_cookies_store.rs"]
mod store;

pub use store::PendingCookies;

use crate::browser_settings::{BrowserSettingsView, view};
use crate::clipboard;
use crate::dialogs;
use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;
use crate::profiles::changed;

/// Ephemeral clipboard timeout for copied raw cookie exports.
const COOKIE_CLIPBOARD_TTL: Duration = Duration::from_secs(60);

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CookieImportPreviewView {
    pub token: String,
    pub file_name: String,
    pub format: CookieImportFormat,
    pub total_cookies: usize,
    pub dropped_entries: usize,
    pub expired_count: usize,
    pub domains: Vec<CookieDomainCount>,
    pub omitted_domains: usize,
    pub fingerprint: Option<ImportedFingerprint>,
    pub browser_running: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitCookieImportView {
    pub cookies: u32,
    pub dropped: usize,
    pub aligned_fields: Vec<String>,
    pub view: BrowserSettingsView,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CookieExportPreviewView {
    pub token: String,
    pub total_cookies: usize,
    pub domains: Vec<CookieDomainCount>,
    pub omitted_domains: usize,
    pub snapshot: BrowserDeviceSnapshot,
}

/// Validates the profile, opens a native file dialog, parses the cookie file or
/// session bundle on the host, and returns a secret-free summary with an opaque
/// profile-scoped token.
#[tauri::command]
pub async fn preview_cookie_import(
    app: AppHandle,
    id: String,
    title: String,
) -> CommandResult<Option<CookieImportPreviewView>> {
    let check_id = id.clone();
    off_main::run(app.clone(), move |_, shared| {
        let _ = shared.core.profile(&check_id)?;
        Ok(())
    })
    .await?;
    let Some(path) = dialogs::pick_file(&app, &title, &["json", "txt"]).await else {
        return Ok(None);
    };
    off_main::run(app, move |_, shared| {
        let core = &shared.core;
        let profile = core.profile(&id)?;
        let file = std::fs::File::open(&path)?;
        let mut bytes = Vec::new();
        file.take(COOKIE_BYTES_MAX as u64 + 1).read_to_end(&mut bytes)?;
        if bytes.len() > COOKIE_BYTES_MAX {
            return Err(anclav_app::AppError::Cookies(CookieFileError::TooLarge).into());
        }
        let text = String::from_utf8(bytes)
            .map_err(|_| anclav_app::AppError::Cookies(CookieFileError::NotCookies))?;
        let preview = BrowserService::<
            anclav_store_fs::FsProfiles,
            crate::core::Runtime,
            anclav_store_fs::FsImages,
        >::preview_cookies(&text)?;
        let browser_running = matches!(
            core.runtime.status(&profile.id).ok(),
            Some(RuntimeStatus::Running {
                browser: Some(BrowserStatus::Running { .. }),
                ..
            })
        );
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let total_cookies = preview.cookies.len();
        let dropped_entries = preview.dropped_entries;
        let expired_count = preview.expired_count;
        let format = preview.format;
        let domains = preview.domains.clone();
        let omitted_domains = preview.omitted_domains;
        let fingerprint = preview.fingerprint.clone();
        let token = shared.pending_cookies.store_import(profile.id, preview);
        Ok(Some(CookieImportPreviewView {
            token,
            file_name,
            format,
            total_cookies,
            dropped_entries,
            expired_count,
            domains,
            omitted_domains,
            fingerprint,
            browser_running,
        }))
    })
    .await
}

/// Commits a previously previewed cookie import for `id`, optionally closing a
/// running browser and applying bundled browser/device settings.
#[tauri::command]
#[allow(
    clippy::too_many_arguments,
    reason = "Tauri command parameters forwarded from the cookie import dialog"
)]
pub async fn commit_cookie_import(
    app: AppHandle,
    id: String,
    token: String,
    selected_domains: Option<Vec<String>>,
    excluded_domains: Option<Vec<String>>,
    apply_fingerprint: bool,
    close_browser_if_open: bool,
) -> CommandResult<CommitCookieImportView> {
    off_main::run(app, move |app, shared| {
        let core = &shared.core;
        let profile = core.profile(&id)?;
        let preview = shared
            .pending_cookies
            .take_import(&profile.id, &token)
            .ok_or_else(|| CommandError::new(Code::Missing))?;
        let svc = core.browser_for(&profile);
        let result = svc.commit_cookie_import(
            &profile.id,
            &preview,
            selected_domains.as_deref(),
            excluded_domains.as_deref(),
            apply_fingerprint,
            close_browser_if_open,
            &mut rand::rng(),
        );
        if result.is_err() {
            shared
                .pending_cookies
                .insert_import(token, profile.id.clone(), preview);
        }
        let outcome = result?;
        if !outcome.aligned_fields.is_empty() {
            changed(app, shared, &profile.id);
        }
        Ok(CommitCookieImportView {
            cookies: outcome.cookies,
            dropped: outcome.dropped,
            aligned_fields: outcome.aligned_fields,
            view: view(shared, &profile.id)?,
        })
    })
    .await
}

/// Discards a pending cookie import or export token from host memory.
#[tauri::command]
pub async fn discard_cookie_session(app: AppHandle, token: String) -> CommandResult<()> {
    off_main::run(app, move |_, shared| {
        shared.pending_cookies.discard(&token);
        Ok(())
    })
    .await
}

/// Loads live cookies (works even while the browser is open) together with
/// domain counts and the profile's browser + device snapshot.
#[tauri::command]
pub async fn prepare_cookie_export(app: AppHandle, id: String) -> CommandResult<CookieExportPreviewView> {
    off_main::run(app, move |_, shared| {
        let core = &shared.core;
        let profile = core.profile(&id)?;
        let prepared = core
            .browser_for(&profile)
            .prepare_cookie_export(&profile.id, &mut rand::rng())?;
        let total_cookies = prepared.cookies.len();
        let domains = prepared.domains.clone();
        let omitted_domains = prepared.omitted_domains;
        let snapshot = prepared.snapshot.clone();
        let token = shared.pending_cookies.store_export(profile.id, prepared);
        Ok(CookieExportPreviewView {
            token,
            total_cookies,
            domains,
            omitted_domains,
            snapshot,
        })
    })
    .await
}

/// Saves a prepared live cookie export for `id` to a user-chosen file (`0600`).
#[tauri::command]
#[allow(
    clippy::too_many_arguments,
    reason = "Tauri command parameters forwarded from the cookie export dialog"
)]
pub async fn save_cookie_export(
    app: AppHandle,
    id: String,
    token: String,
    format: CookieExportFormat,
    selected_domains: Option<Vec<String>>,
    excluded_domains: Option<Vec<String>>,
    include_snapshot: bool,
    title: String,
) -> CommandResult<Option<usize>> {
    let check_id = id.clone();
    let check_token = token.clone();
    off_main::run(app.clone(), move |_, shared| {
        let profile = shared.core.profile(&check_id)?;
        if !shared.pending_cookies.has_export(&profile.id, &check_token) {
            return Err(CommandError::new(Code::Missing));
        }
        Ok(())
    })
    .await?;
    let (name, ext) = match format {
        CookieExportFormat::Json => ("cookies.json", "json"),
        CookieExportFormat::Netscape => ("cookies.txt", "txt"),
        CookieExportFormat::Bundle => ("browser-session.json", "json"),
    };
    let Some(path) = dialogs::save_file(&app, &title, name, &[ext]).await else {
        return Ok(None);
    };
    off_main::run(app, move |_, shared| {
        let profile = shared.core.profile(&id)?;
        let (text, count) = shared
            .pending_cookies
            .render_export(
                &profile.id,
                &token,
                format,
                selected_domains.as_deref(),
                excluded_domains.as_deref(),
                include_snapshot,
            )
            .ok_or_else(|| CommandError::new(Code::Missing))?;
        anclav_store_fs::write_private_text(&path, &text)?;
        Ok(Some(count))
    })
    .await
}

/// Copies either the profile's non-secret browser & device snapshot (when
/// `token` is `None` — works even while the VM is stopped!) or a prepared
/// cookie export (when `token` is `Some` — auto-cleared after 60s) to the
/// clipboard.
#[tauri::command]
#[allow(
    clippy::too_many_arguments,
    reason = "Tauri command parameters forwarded from the cookie export dialog"
)]
pub async fn copy_browser_export(
    app: AppHandle,
    id: String,
    token: Option<String>,
    format: Option<CookieExportFormat>,
    selected_domains: Option<Vec<String>>,
    excluded_domains: Option<Vec<String>>,
    include_snapshot: bool,
) -> CommandResult<usize> {
    off_main::run(app, move |app, shared| {
        let core = &shared.core;
        let profile = core.profile(&id)?;
        if let Some(tok) = token {
            let fmt = format.unwrap_or(CookieExportFormat::Bundle);
            let (text, count) = shared
                .pending_cookies
                .render_export(
                    &profile.id,
                    &tok,
                    fmt,
                    selected_domains.as_deref(),
                    excluded_domains.as_deref(),
                    include_snapshot,
                )
                .ok_or_else(|| CommandError::new(Code::Missing))?;
            clipboard::write_ephemeral(app, &text, COOKIE_CLIPBOARD_TTL)?;
            return Ok(count);
        }
        let snapshot = core
            .browser_for(&profile)
            .device_snapshot(&profile.id, &mut rand::rng())?;
        let text = format_device_snapshot_json(&snapshot);
        clipboard::write(&text)?;
        Ok(0)
    })
    .await
}

#[cfg(test)]
#[path = "browser_cookies_tests.rs"]
mod tests;
