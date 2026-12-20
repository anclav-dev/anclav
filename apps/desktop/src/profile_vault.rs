//! Per-profile encrypted Vault Tauri commands (CRUD, reveal, live TOTP, ephemeral copy).

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use anclav_app::AppError;
use anclav_domain::{
    ProfileVaultError, TotpCode, VaultEntry, VaultEntryId, VaultEntryInput, VaultEntrySummary, VaultSecret,
};
use serde::{Deserialize, Serialize};
use crate::{AppHandle, WebviewWindow};
use zeroize::Zeroizing;

use crate::clipboard::{self, SECRET_CLIPBOARD_TTL};
use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;
use crate::views;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultEntrySummaryView {
    pub id: String,
    pub label: String,
    pub username: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    pub has_secret: bool,
    pub has_totp: bool,
    pub has_notes: bool,
    pub updated_at_unix: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultEntryRevealedView {
    pub id: String,
    pub label: String,
    pub username: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    pub secret: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub totp_secret: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    pub updated_at_unix: u64,
}

impl fmt::Debug for VaultEntryRevealedView {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VaultEntryRevealedView")
            .field("id", &self.id)
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultEntryInputRequest {
    pub label: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub secret: String,
    #[serde(default)]
    pub totp_secret: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

impl fmt::Debug for VaultEntryInputRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VaultEntryInputRequest")
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TotpCodeView {
    pub code: String,
    pub remaining_secs: u64,
    pub period: u64,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VaultCopyField {
    Username,
    Secret,
    Totp,
    Notes,
}

pub(crate) fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub(crate) fn entry_id(raw: &str) -> CommandResult<VaultEntryId> {
    VaultEntryId::try_from(raw).map_err(|_| CommandError::new(Code::VaultNotFound))
}

pub(crate) fn summary_view(s: VaultEntrySummary) -> VaultEntrySummaryView {
    VaultEntrySummaryView {
        id: s.id.to_string(),
        label: s.label,
        username: s.username,
        url: s.url,
        has_secret: s.has_secret,
        has_totp: s.has_totp,
        has_notes: s.has_notes,
        updated_at_unix: s.updated_at_unix,
    }
}

fn revealed_view(e: VaultEntry) -> VaultEntryRevealedView {
    VaultEntryRevealedView {
        id: e.id.to_string(),
        label: e.label,
        username: e.username,
        url: e.url,
        secret: e.secret.as_str().to_owned(),
        totp_secret: e.totp_secret.as_ref().map(|s| s.as_str().to_owned()),
        notes: e.notes.as_ref().map(|s| s.as_str().to_owned()),
        updated_at_unix: e.updated_at_unix,
    }
}

fn to_input(req: VaultEntryInputRequest) -> VaultEntryInput {
    VaultEntryInput {
        label: req.label,
        username: req.username,
        url: req.url,
        secret: VaultSecret::new(req.secret),
        totp_secret: req.totp_secret.map(VaultSecret::new),
        notes: req.notes.map(VaultSecret::new),
    }
}

fn totp_view(code: TotpCode) -> TotpCodeView {
    TotpCodeView {
        code: code.code,
        remaining_secs: code.remaining_secs,
        period: code.period,
    }
}

/// Maps vault domain errors to structured UI error codes (`error_codes.rs` forwards here).
pub fn command_error(e: &AppError) -> CommandError {
    let AppError::Vault(err) = e else {
        return CommandError::failed(e);
    };
    match err {
        ProfileVaultError::EntryNotFound => CommandError::new(Code::VaultNotFound),
        ProfileVaultError::InvalidId => CommandError::new(Code::VaultValue).with("why", "invalidId"),
        ProfileVaultError::EmptyLabel => CommandError::new(Code::VaultValue).with("why", "emptyLabel"),
        ProfileVaultError::LabelTooLong { max } => CommandError::new(Code::VaultValue)
            .with("why", "labelTooLong")
            .with("max", max),
        ProfileVaultError::ControlChars(field) => CommandError::new(Code::VaultValue)
            .with("why", "controlChars")
            .with("field", field),
        ProfileVaultError::UsernameTooLong { max } => CommandError::new(Code::VaultValue)
            .with("why", "usernameTooLong")
            .with("max", max),
        ProfileVaultError::UrlTooLong { max } => CommandError::new(Code::VaultValue)
            .with("why", "urlTooLong")
            .with("max", max),
        ProfileVaultError::SecretTooLong { max } => CommandError::new(Code::VaultValue)
            .with("why", "secretTooLong")
            .with("max", max),
        ProfileVaultError::NotesTooLong { max } => CommandError::new(Code::VaultValue)
            .with("why", "notesTooLong")
            .with("max", max),
        ProfileVaultError::InvalidTotp => CommandError::new(Code::VaultValue).with("why", "invalidTotp"),
        ProfileVaultError::TooManyEntries { max } => CommandError::new(Code::VaultValue)
            .with("why", "tooMany")
            .with("max", max),
        ProfileVaultError::NoTotp => CommandError::new(Code::VaultValue).with("why", "noTotp"),
    }
}

/// Enforces that `main` may access any profile's Vault, while a `browser-*`
/// window may ONLY access the Vault of its own profile. Any cross-profile
/// request or other window label is rejected.
pub(crate) fn ensure_vault_scope(window_label: &str, profile_id: &str) -> CommandResult<()> {
    if window_label == crate::window::MAIN {
        return Ok(());
    }
    if !profile_id.is_empty() && crate::browser_window::profile_of(window_label) == Some(profile_id) {
        return Ok(());
    }
    Err(CommandError::new(Code::Internal))
}

#[tauri::command]
pub async fn list_vault_entries(
    app: AppHandle,
    window: WebviewWindow,
    id: String,
) -> CommandResult<Vec<VaultEntrySummaryView>> {
    ensure_vault_scope(window.label(), &id)?;
    off_main::run(app, move |_, shared| {
        shared.core.prepare_secrets();
        let pid = views::profile_id(&id)?;
        let entries = shared.core.profile_vault().list(&pid)?;
        Ok(entries.into_iter().map(summary_view).collect())
    })
    .await
}

#[tauri::command]
pub async fn reveal_vault_entry(
    app: AppHandle,
    window: WebviewWindow,
    id: String,
    entry_id: String,
) -> CommandResult<VaultEntryRevealedView> {
    ensure_vault_scope(window.label(), &id)?;
    off_main::run(app, move |_, shared| {
        shared.core.prepare_secrets();
        let pid = views::profile_id(&id)?;
        let eid = self::entry_id(&entry_id)?;
        let entry = shared.core.profile_vault().reveal(&pid, &eid)?;
        Ok(revealed_view(entry))
    })
    .await
}

#[tauri::command]
pub async fn add_vault_entry(
    app: AppHandle,
    window: WebviewWindow,
    id: String,
    input: VaultEntryInputRequest,
) -> CommandResult<VaultEntrySummaryView> {
    ensure_vault_scope(window.label(), &id)?;
    off_main::run(app, move |_, shared| {
        shared.core.prepare_secrets();
        let pid = views::profile_id(&id)?;
        let summary = shared
            .core
            .profile_vault()
            .add(&pid, to_input(input), now_unix())?;
        Ok(summary_view(summary))
    })
    .await
}

#[tauri::command]
pub async fn update_vault_entry(
    app: AppHandle,
    id: String,
    entry_id: String,
    input: VaultEntryInputRequest,
) -> CommandResult<VaultEntrySummaryView> {
    off_main::run(app, move |_, shared| {
        shared.core.prepare_secrets();
        let pid = views::profile_id(&id)?;
        let eid = self::entry_id(&entry_id)?;
        let summary = shared
            .core
            .profile_vault()
            .update(&pid, &eid, to_input(input), now_unix())?;
        Ok(summary_view(summary))
    })
    .await
}

#[tauri::command]
pub async fn delete_vault_entry(app: AppHandle, id: String, entry_id: String) -> CommandResult<()> {
    off_main::run(app, move |_, shared| {
        shared.core.prepare_secrets();
        let pid = views::profile_id(&id)?;
        let eid = self::entry_id(&entry_id)?;
        shared.core.profile_vault().remove(&pid, &eid)?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn vault_totp_code(
    app: AppHandle,
    window: WebviewWindow,
    id: String,
    entry_id: String,
) -> CommandResult<TotpCodeView> {
    ensure_vault_scope(window.label(), &id)?;
    off_main::run(app, move |_, shared| {
        shared.core.prepare_secrets();
        let pid = views::profile_id(&id)?;
        let eid = self::entry_id(&entry_id)?;
        let code = shared.core.profile_vault().totp_code(&pid, &eid, now_unix())?;
        Ok(totp_view(code))
    })
    .await
}

#[tauri::command]
pub async fn copy_vault_field(
    app: AppHandle,
    window: WebviewWindow,
    id: String,
    entry_id: String,
    field: VaultCopyField,
) -> CommandResult<()> {
    ensure_vault_scope(window.label(), &id)?;
    off_main::run(app, move |app, shared| {
        shared.core.prepare_secrets();
        let pid = views::profile_id(&id)?;
        let eid = self::entry_id(&entry_id)?;
        match field {
            VaultCopyField::Username => {
                let entry = shared.core.profile_vault().reveal(&pid, &eid)?;
                clipboard::write(&entry.username)
            }
            VaultCopyField::Secret => {
                let entry = shared.core.profile_vault().reveal(&pid, &eid)?;
                clipboard::write_ephemeral(app, entry.secret.into_zeroizing(), SECRET_CLIPBOARD_TTL)
            }
            VaultCopyField::Notes => {
                let entry = shared.core.profile_vault().reveal(&pid, &eid)?;
                let notes = entry
                    .notes
                    .map_or_else(|| Zeroizing::new(String::new()), VaultSecret::into_zeroizing);
                clipboard::write_ephemeral(app, notes, SECRET_CLIPBOARD_TTL)
            }
            VaultCopyField::Totp => {
                let code = shared.core.profile_vault().totp_code(&pid, &eid, now_unix())?;
                clipboard::write_ephemeral(app, Zeroizing::new(code.code), SECRET_CLIPBOARD_TTL)
            }
        }
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vault_scope_allows_main_and_same_profile_browser_only() {
        assert!(ensure_vault_scope("main", "work").is_ok());
        assert!(ensure_vault_scope("main", "personal").is_ok());
        assert!(ensure_vault_scope("browser-work", "work").is_ok());

        for (label, target) in [
            ("browser-work", "personal"),
            ("browser-work", "work-2"),
            ("browser-work", ""),
            ("browser-", ""),
            ("browser-", "work"),
            ("terminal-work", "work"),
            ("tray", "work"),
            ("unknown", "work"),
            ("", "work"),
        ] {
            let err = ensure_vault_scope(label, target).unwrap_err();
            assert_eq!(err.code, Code::Internal, "label={label:?} target={target:?}");
        }
    }
}
