//! On-demand, read-only Camoufox saved logins Tauri commands (and 1-click Save to Vault).

use std::fmt;

use anclav_app::{BrowserLoginsList, browser_login_to_vault_input};
use anclav_domain::{BrowserLoginRevealed, BrowserLoginSummary};
use serde::{Deserialize, Serialize};
use crate::AppHandle;

use crate::clipboard::{self, SECRET_CLIPBOARD_TTL};
use crate::error::CommandResult;
use crate::off_main;
use crate::profile_vault::{VaultEntrySummaryView, now_unix, summary_view};
use crate::views;

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BrowserLoginCopyField {
    Username,
    Password,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserLoginSummaryView {
    pub id: String,
    pub hostname: String,
    pub username: String,
    pub time_password_changed: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserLoginRevealedView {
    pub id: String,
    pub hostname: String,
    pub username: String,
    pub password: String,
    pub time_password_changed: u64,
}

impl fmt::Debug for BrowserLoginRevealedView {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BrowserLoginRevealedView")
            .field("id", &self.id)
            .field("hostname", &self.hostname)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserLoginsView {
    pub status: &'static str,
    pub logins: Vec<BrowserLoginSummaryView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserLoginsImportView {
    pub imported: usize,
    pub duplicates: usize,
    pub limit_reached: usize,
    pub primary_password_protected: bool,
    pub entries: Vec<VaultEntrySummaryView>,
}

fn login_summary_view(s: BrowserLoginSummary) -> BrowserLoginSummaryView {
    BrowserLoginSummaryView {
        id: s.id,
        hostname: s.hostname,
        username: s.username,
        time_password_changed: s.time_password_changed,
    }
}

fn login_revealed_view(e: BrowserLoginRevealed) -> BrowserLoginRevealedView {
    BrowserLoginRevealedView {
        id: e.id,
        hostname: e.hostname,
        username: e.username,
        password: e.password.as_str().to_owned(),
        time_password_changed: e.time_password_changed,
    }
}

#[tauri::command]
pub async fn list_browser_logins(app: AppHandle, id: String) -> CommandResult<BrowserLoginsView> {
    off_main::run(app, move |_, shared| {
        let pid = views::profile_id(&id)?;
        let outcome = shared.core.browser_logins().list(&pid)?;
        let view = match outcome {
            BrowserLoginsList::Ready(items) => BrowserLoginsView {
                status: "ready",
                logins: items.into_iter().map(login_summary_view).collect(),
            },
            BrowserLoginsList::NoBrowser => BrowserLoginsView {
                status: "noBrowser",
                logins: Vec::new(),
            },
            BrowserLoginsList::MachineStopped => BrowserLoginsView {
                status: "machineStopped",
                logins: Vec::new(),
            },
            BrowserLoginsList::PrimaryPasswordProtected => BrowserLoginsView {
                status: "primaryPassword",
                logins: Vec::new(),
            },
        };
        Ok(view)
    })
    .await
}

#[tauri::command]
pub async fn reveal_browser_login(
    app: AppHandle,
    id: String,
    login_id: String,
) -> CommandResult<BrowserLoginRevealedView> {
    off_main::run(app, move |_, shared| {
        let pid = views::profile_id(&id)?;
        let login = shared.core.browser_logins().reveal(&pid, &login_id)?;
        Ok(login_revealed_view(login))
    })
    .await
}

#[tauri::command]
pub async fn copy_browser_login(
    app: AppHandle,
    id: String,
    login_id: String,
    field: BrowserLoginCopyField,
) -> CommandResult<()> {
    off_main::run(app, move |app, shared| {
        let pid = views::profile_id(&id)?;
        let login = shared.core.browser_logins().reveal(&pid, &login_id)?;
        match field {
            BrowserLoginCopyField::Username => clipboard::write(&login.username),
            BrowserLoginCopyField::Password => {
                clipboard::write_ephemeral(app, login.password.into_zeroizing(), SECRET_CLIPBOARD_TTL)
            }
        }
    })
    .await
}

#[tauri::command]
pub async fn save_browser_login_to_vault(
    app: AppHandle,
    id: String,
    login_id: String,
) -> CommandResult<VaultEntrySummaryView> {
    off_main::run(app, move |_, shared| {
        shared.core.prepare_secrets();
        let pid = views::profile_id(&id)?;
        let login = shared.core.browser_logins().reveal(&pid, &login_id)?;
        let input = browser_login_to_vault_input(login);
        let summary = shared.core.profile_vault().add(&pid, input, now_unix())?;
        Ok(summary_view(summary))
    })
    .await
}

#[tauri::command]
pub async fn import_all_browser_logins_to_vault(
    app: AppHandle,
    id: String,
) -> CommandResult<BrowserLoginsImportView> {
    off_main::run(app, move |_, shared| {
        shared.core.prepare_secrets();
        let pid = views::profile_id(&id)?;
        let vault_svc = shared.core.profile_vault();
        let outcome = shared
            .core
            .browser_logins()
            .import_all_to_vault(&vault_svc, &pid, now_unix())?;
        Ok(BrowserLoginsImportView {
            imported: outcome.imported,
            duplicates: outcome.duplicates,
            limit_reached: outcome.limit_reached,
            primary_password_protected: outcome.primary_password_protected,
            entries: outcome.entries.into_iter().map(summary_view).collect(),
        })
    })
    .await
}
