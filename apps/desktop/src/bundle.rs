//! Encrypted single-file profile export & import (`.anclav` bundle) desktop commands.
//!
//! File paths chosen via native macOS open/save sheets stay on the Rust side behind
//! random tokens (`BundlePaths`) so the webview can only read/write/reveal paths
//! explicitly chosen by the user.

use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::AppHandle;
use anclav_domain::{
    BundleDiskMode, BundleExportOptions, BundleImportOptions, EventKind, MachineEvent,
};
use rand::{Rng, rng};
use zeroize::Zeroizing;

#[path = "bundle_views.rs"]
mod bundle_views;
pub(crate) use bundle_views::command_error;
pub use bundle_views::{
    BundleExportInfoView, BundleExportResultView, BundleManifestView, BundlePathChoice,
};

use crate::dialogs;
use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;
use crate::views::{self, ProfileSummary};

const PATHS_KEPT: usize = 8;
const BUNDLE_EXTENSION: &str = "anclav";
/// Native file-panel tokens expire after 15 minutes so stale paths cannot linger.
const PATH_TOKEN_TTL: Duration = Duration::from_secs(15 * 60);

type PathSlot = Mutex<Vec<(String, PathBuf, Instant)>>;

/// Remembers paths picked in native panels or just exported, keyed by opaque expiring tokens.
#[derive(Debug, Default)]
pub struct BundlePaths {
    export_dests: PathSlot,
    import_sources: PathSlot,
    reveal_targets: PathSlot,
}

impl BundlePaths {
    fn prune_expired(all: &mut Vec<(String, PathBuf, Instant)>, now: Instant) {
        all.retain(|(_, _, created)| now.saturating_duration_since(*created) < PATH_TOKEN_TTL);
    }

    fn remember_at(slot: &PathSlot, path: PathBuf, now: Instant) -> String {
        let token = format!("{:032x}", rng().random::<u128>());
        let mut all = slot.lock().unwrap_or_else(PoisonError::into_inner);
        Self::prune_expired(&mut all, now);
        if all.len() >= PATHS_KEPT {
            all.remove(0);
        }
        all.push((token.clone(), path, now));
        token
    }

    fn remember(slot: &PathSlot, path: PathBuf) -> String {
        Self::remember_at(slot, path, Instant::now())
    }

    fn take_at(slot: &PathSlot, token: &str, now: Instant) -> Option<PathBuf> {
        let mut all = slot.lock().unwrap_or_else(PoisonError::into_inner);
        Self::prune_expired(&mut all, now);
        let at = all.iter().position(|(t, _, _)| t == token)?;
        Some(all.remove(at).1)
    }

    fn take(slot: &PathSlot, token: &str) -> Option<PathBuf> {
        Self::take_at(slot, token, Instant::now())
    }

    fn peek_at(slot: &PathSlot, token: &str, now: Instant) -> Option<PathBuf> {
        let mut all = slot.lock().unwrap_or_else(PoisonError::into_inner);
        Self::prune_expired(&mut all, now);
        all.iter().find(|(t, _, _)| t == token).map(|(_, p, _)| p.clone())
    }

    fn peek(slot: &PathSlot, token: &str) -> Option<PathBuf> {
        Self::peek_at(slot, token, Instant::now())
    }
}

fn choose_again() -> CommandError {
    CommandError::new(Code::Bundle).with("why", "chooseFileAgain")
}

fn file_name_of(path: &std::path::Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// Appends `.anclav` only when missing AND the suffixed path does not already exist,
/// so we never silently overwrite an existing file the user did not confirm in the Save sheet.
fn resolve_export_path(path: PathBuf) -> PathBuf {
    let has_ext = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(BUNDLE_EXTENSION));
    if has_ext {
        return path;
    }
    let mut os = path.clone().into_os_string();
    os.push(".");
    os.push(BUNDLE_EXTENSION);
    let suffixed = PathBuf::from(os);
    if matches!(fs::symlink_metadata(&suffixed), Err(e) if e.kind() == io::ErrorKind::NotFound) {
        suffixed
    } else {
        path
    }
}

#[tauri::command]
pub async fn profile_bundle_info(app: AppHandle, id: String) -> CommandResult<BundleExportInfoView> {
    off_main::run(app, move |_, shared| {
        let pid = views::profile_id(&id)?;
        let info = shared.core.bundles().export_info(&pid)?;
        Ok(BundleExportInfoView {
            is_local: info.is_local,
            encrypted: info.encrypted,
            disk_exists: info.disk_exists,
            disk_allocated_bytes: info.disk_allocated_bytes,
            disk_logical_bytes: info.disk_logical_bytes,
            max_disk_bytes: anclav_domain::BUNDLE_MAX_DISK_BYTES,
            disk_arch: info.disk_arch,
            user_data_available: info.user_data_available,
            browser_running: info.browser_running,
            has_secrets: info.has_secrets,
            suggested_file_name: format!("{}.{BUNDLE_EXTENSION}", pid.as_str()),
        })
    })
    .await
}

#[tauri::command]
pub async fn choose_export_bundle_path(
    app: AppHandle,
    id: String,
) -> CommandResult<Option<BundlePathChoice>> {
    let pid = views::profile_id(&id)?;
    let default_name = format!("{}.{BUNDLE_EXTENSION}", pid.as_str());
    let Some(picked) = dialogs::save_file(&app, "Export profile", &default_name, &[BUNDLE_EXTENSION]).await
    else {
        return Ok(None);
    };
    let path = resolve_export_path(picked);
    off_main::run(app, move |_, shared| {
        let file_name = file_name_of(&path);
        let token = BundlePaths::remember(&shared.bundle_paths.export_dests, path);
        Ok(Some(BundlePathChoice { token, file_name }))
    })
    .await
}

#[tauri::command]
pub async fn choose_import_bundle_path(app: AppHandle) -> CommandResult<Option<BundlePathChoice>> {
    let Some(path) = dialogs::pick_file(&app, "Import profile", &[BUNDLE_EXTENSION]).await else {
        return Ok(None);
    };
    off_main::run(app, move |_, shared| {
        let file_name = file_name_of(&path);
        let token = BundlePaths::remember(&shared.bundle_paths.import_sources, path);
        Ok(Some(BundlePathChoice { token, file_name }))
    })
    .await
}

#[expect(clippy::too_many_arguments, reason = "Tauri IPC command parameters")]
#[tauri::command]
pub async fn export_profile_bundle(
    app: AppHandle,
    id: String,
    path_token: String,
    passphrase: String,
    include_secrets: bool,
    include_disk: bool,
    legacy_format: Option<bool>,
    disk_mode: Option<String>,
) -> CommandResult<BundleExportResultView> {
    let passphrase = Zeroizing::new(passphrase);
    off_main::run(app, move |app, shared| {
        let pid = views::profile_id(&id)?;
        let mode = bundle_views::parse_disk_mode(disk_mode.as_deref(), include_disk)?;
        let out_path =
            BundlePaths::peek(&shared.bundle_paths.export_dests, &path_token).ok_or_else(choose_again)?;
        let remote_profile = shared
            .core
            .profile_service()
            .get(&pid)
            .ok()
            .filter(|p| !p.location.is_local());
        if include_secrets || (mode == BundleDiskMode::UserData && remote_profile.is_some()) {
            shared.core.prepare_secrets();
            if let Some(ref p) = remote_profile {
                let _ = shared.core.runtime.status_for(p);
            }
        }
        let guest_data = shared.core.ssh_user_data();
        let report = shared.core.bundles().export_with_guest_data(
            &pid,
            &out_path,
            passphrase.as_str(),
            BundleExportOptions {
                include_secrets,
                disk_mode: mode,
                legacy_format: legacy_format.unwrap_or_default(),
            },
            env!("CARGO_PKG_VERSION"),
            Some(&guest_data),
        )?;
        let _ = BundlePaths::take(&shared.bundle_paths.export_dests, &path_token);
        let event = MachineEvent::new(EventKind::ProfileExported)
            .fact("secrets", yes_no(report.manifest.includes_secrets))
            .fact("disk", yes_no(report.manifest.includes_disk))
            .fact("user_data", yes_no(report.manifest.includes_user_data));
        crate::events::record(app, &shared.core, &pid, event);
        let file_name = file_name_of(&out_path);
        let reveal_token = BundlePaths::remember(&shared.bundle_paths.reveal_targets, out_path);
        Ok(BundleExportResultView {
            manifest: report.manifest.into(),
            output_bytes: report.output_bytes,
            file_name,
            reveal_token,
        })
    })
    .await
}

#[tauri::command]
pub async fn reveal_bundle_file(app: AppHandle, token: String) -> CommandResult<()> {
    off_main::run(app, move |_, shared| {
        let path = BundlePaths::peek(&shared.bundle_paths.reveal_targets, &token).ok_or_else(choose_again)?;
        crate::project_views::reveal(&path)?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn inspect_profile_bundle(
    app: AppHandle,
    path_token: String,
    passphrase: String,
) -> CommandResult<BundleManifestView> {
    let passphrase = Zeroizing::new(passphrase);
    off_main::run(app, move |_, shared| {
        let in_path =
            BundlePaths::peek(&shared.bundle_paths.import_sources, &path_token).ok_or_else(choose_again)?;
        let manifest = shared.core.bundles().inspect(&in_path, passphrase.as_str())?;
        Ok(manifest.into())
    })
    .await
}

#[tauri::command]
pub async fn import_profile_bundle(
    app: AppHandle,
    path_token: String,
    passphrase: String,
    name: Option<String>,
    approved_disk_bytes: Option<u64>,
) -> CommandResult<ProfileSummary> {
    let passphrase = Zeroizing::new(passphrase);
    off_main::run(app, move |app, shared| {
        let in_path =
            BundlePaths::peek(&shared.bundle_paths.import_sources, &path_token).ok_or_else(choose_again)?;
        shared.core.prepare_secrets();
        let clean_name = name.map(|n| n.trim().to_owned()).filter(|n| !n.is_empty());
        let (profile, manifest) = shared.core.bundles().import(
            &in_path,
            passphrase.as_str(),
            &BundleImportOptions {
                name_override: clean_name,
                approved_disk_bytes,
            },
        )?;
        let _ = BundlePaths::take(&shared.bundle_paths.import_sources, &path_token);
        let event = MachineEvent::new(EventKind::ProfileImported)
            .fact("secrets", yes_no(manifest.includes_secrets))
            .fact("disk", yes_no(manifest.includes_disk))
            .fact("user_data", yes_no(manifest.includes_user_data));
        crate::events::record(app, &shared.core, &profile.id, event);
        crate::profiles::changed(app, shared, &profile.id);
        let summary = crate::profiles::detail(shared, &profile)?.summary;
        Ok(summary)
    })
    .await
}

const fn yes_no(flag: bool) -> &'static str {
    if flag { "yes" } else { "no" }
}

#[cfg(test)]
#[path = "bundle_tests.rs"]
mod tests;
