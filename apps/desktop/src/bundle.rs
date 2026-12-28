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
    BundleError, BundleExportOptions, BundleImportOptions, BundleManifest, EventKind, MachineEvent,
};
use rand::{Rng, rng};
use serde::Serialize;
use zeroize::Zeroizing;

use crate::dialogs;
use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;
use crate::views::{self, ProfileSummary, ResourcesView};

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BundlePathChoice {
    pub token: String,
    pub file_name: String,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "serialized UI export capability flags"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleExportInfoView {
    pub is_local: bool,
    pub encrypted: bool,
    pub disk_exists: bool,
    pub disk_allocated_bytes: u64,
    pub disk_logical_bytes: u64,
    pub max_disk_bytes: u64,
    pub has_secrets: bool,
    pub suggested_file_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleManifestView {
    pub format_version: u16,
    pub exported_at_unix: u64,
    pub app_version: String,
    pub profile_name: String,
    pub resources: ResourcesView,
    pub exit_kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_endpoint: Option<String>,
    pub modules: Vec<String>,
    pub includes_secrets: bool,
    pub secret_count: usize,
    pub includes_disk: bool,
    pub requires_disk_confirmation: bool,
    pub disk_logical_bytes: u64,
    pub disk_allocated_bytes: u64,
}

impl From<BundleManifest> for BundleManifestView {
    fn from(m: BundleManifest) -> Self {
        Self {
            format_version: m.format_version,
            exported_at_unix: m.exported_at_unix,
            app_version: m.app_version,
            profile_name: m.profile_name,
            resources: m.resources.into(),
            exit_kind: m.exit_kind,
            exit_endpoint: m.exit_endpoint,
            modules: m.modules,
            includes_secrets: m.includes_secrets,
            secret_count: m.secret_count,
            includes_disk: m.includes_disk,
            requires_disk_confirmation: m.includes_disk
                && m.disk_logical_bytes > BundleImportOptions::DEFAULT_DISK_LIMIT,
            disk_logical_bytes: m.disk_logical_bytes,
            disk_allocated_bytes: m.disk_allocated_bytes,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleExportResultView {
    pub manifest: BundleManifestView,
    pub output_bytes: u64,
    pub file_name: String,
    pub reveal_token: String,
}

/// Maps a [`BundleError`] to a structured [`CommandError`] for the UI.
pub(crate) fn command_error(err: &BundleError) -> CommandError {
    match err {
        BundleError::PassphraseTooShort { min } => CommandError::new(Code::Bundle)
            .with("why", "passphraseTooShort")
            .with("min", min),
        BundleError::PassphraseTooLong { max } => CommandError::new(Code::Bundle)
            .with("why", "passphraseTooLong")
            .with("max", max),
        BundleError::InvalidFormat => CommandError::new(Code::Bundle).with("why", "invalidFormat"),
        BundleError::UnsupportedVersion(v) => CommandError::new(Code::Bundle)
            .with("why", "unsupportedVersion")
            .with("version", v),
        BundleError::InvalidPassphraseOrCorrupt => {
            CommandError::new(Code::Bundle).with("why", "invalidPassphraseOrCorrupt")
        }
        BundleError::InsufficientDiskSpace => {
            CommandError::new(Code::Bundle).with("why", "insufficientDiskSpace")
        }
        BundleError::LargeDiskConfirmationRequired => {
            CommandError::new(Code::Bundle).with("why", "largeDiskConfirmationRequired")
        }
        BundleError::TooLarge => CommandError::new(Code::Bundle).with("why", "tooLarge"),
        BundleError::SymlinkRefused => CommandError::new(Code::Bundle).with("why", "symlinkRefused"),
        BundleError::ServerDiskUnsupported => {
            CommandError::new(Code::Bundle).with("why", "serverDiskUnsupported")
        }
        BundleError::EncryptedDiskUnsupported => {
            CommandError::new(Code::Bundle).with("why", "encryptedDiskUnsupported")
        }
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

#[tauri::command]
pub async fn export_profile_bundle(
    app: AppHandle,
    id: String,
    path_token: String,
    passphrase: String,
    include_secrets: bool,
    include_disk: bool,
    legacy_format: Option<bool>,
) -> CommandResult<BundleExportResultView> {
    let passphrase = Zeroizing::new(passphrase);
    off_main::run(app, move |app, shared| {
        let pid = views::profile_id(&id)?;
        let out_path =
            BundlePaths::peek(&shared.bundle_paths.export_dests, &path_token).ok_or_else(choose_again)?;
        if include_secrets {
            shared.core.prepare_secrets();
        }
        let report = shared.core.bundles().export(
            &pid,
            &out_path,
            passphrase.as_str(),
            BundleExportOptions {
                include_secrets,
                include_disk,
                legacy_format: legacy_format.unwrap_or_default(),
            },
            env!("CARGO_PKG_VERSION"),
        )?;
        let _ = BundlePaths::take(&shared.bundle_paths.export_dests, &path_token);
        let event = MachineEvent::new(EventKind::ProfileExported)
            .fact("secrets", yes_no(report.manifest.includes_secrets))
            .fact("disk", yes_no(report.manifest.includes_disk));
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
            .fact("disk", yes_no(manifest.includes_disk));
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
