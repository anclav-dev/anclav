//! Settings → Secrets (ADR 0021): which store keeps the profiles' secrets, how
//! each stands, unlocking one, and moving every secret to another, item by item
//! (each step heard as `secrets-move`).

use std::sync::Arc;

use anclav_app::{
    MoveKey, MoveStep, SecretStore, StoreError, StoreKind, StoreState, move_secrets, secrets_to_move,
};
use anclav_store_fs::{DEFAULT_PLACE, MasterKeyBackend, SecretStoreSettings};
use serde::{Deserialize, Serialize};
use tauri::Emitter;
use crate::AppHandle;
use zeroize::Zeroizing;

use crate::core::Core;
use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;

/// Each step of a move, for its list.
pub const MOVE_EVENT: &str = "secrets-move";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreRow {
    pub kind: &'static str,
    pub version: Option<String>,
    /// ready, locked, signedOut or noProgram.
    pub state: &'static str,
}

/// Where the secrets are to go, as the page sends it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub kind: String,
    pub onepassword_vault: String,
    pub bitwarden_folder: String,
    pub bitwarden_collection: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SecretStoreView {
    /// The store in use and where in it.
    pub chosen: Place,
    pub stores: Vec<StoreRow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub master_key_backend: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveRow {
    pub key: String,
    /// The profile's, server's or proxy's name; none for secrets no profile owns any more.
    pub name: Option<String>,
    pub server: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub proxy: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveEvent {
    pub key: String,
    /// copying, copied, failed or undone.
    pub step: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveDone {
    pub moved: usize,
    /// Copied, yet still in the old store too: removing them there failed.
    pub left_in_old: usize,
    /// The old and the new store were one place under two names: removing
    /// stopped, and what was removed was written again.
    pub shared_items: bool,
    /// Removed and not written again: lost.
    pub lost: usize,
    pub view: SecretStoreView,
}

/// A secret store's failure, with the store's name for the words.
pub fn error(e: &StoreError) -> CommandError {
    let (code, kind) = match e {
        StoreError::Locked(k) => (Code::StoreLocked, k),
        StoreError::WrongPassword(k) => (Code::StorePassword, k),
        StoreError::SignedOut(k) => (Code::StoreSignedOut, k),
        StoreError::NoProgram(k) => (Code::StoreMissing, k),
        StoreError::Late(k) => (Code::StoreLate, k),
        StoreError::Failed(k, why) => {
            return CommandError::new(Code::StoreFailed)
                .with("store", k)
                .with("detail", why);
        }
    };
    CommandError::new(code).with("store", kind)
}

fn place(s: &SecretStoreSettings) -> Place {
    Place {
        kind: s.kind.as_str().to_owned(),
        onepassword_vault: if s.kind == StoreKind::OnePassword {
            s.onepassword_vault.clone()
        } else {
            DEFAULT_PLACE.to_owned()
        },
        bitwarden_folder: if s.kind == StoreKind::Bitwarden {
            s.bitwarden_folder.clone()
        } else {
            DEFAULT_PLACE.to_owned()
        },
        bitwarden_collection: if s.kind == StoreKind::Bitwarden {
            s.bitwarden_collection.clone()
        } else {
            None
        },
    }
}

fn settings_of(p: Place, master_key_backend: MasterKeyBackend) -> CommandResult<SecretStoreSettings> {
    let kind = p.kind.parse::<StoreKind>().map_err(CommandError::internal)?;
    SecretStoreSettings {
        kind,
        onepassword_vault: p.onepassword_vault,
        // Pinned to the account signed in as the secrets move (`Vault::pinned`).
        onepassword_account: None,
        bitwarden_folder: p.bitwarden_folder,
        bitwarden_collection: p.bitwarden_collection,
        master_key_backend,
    }
    .checked()
    .map_err(|e| {
        CommandError::new(Code::StorePlace).with(
            "why",
            match e {
                anclav_store_fs::PlaceError::Name => "name",
                anclav_store_fs::PlaceError::Collection => "collection",
            },
        )
    })
}

/// A failure of the vault, typed as the use cases type it.
fn store_failure(e: anclav_app::AdapterError) -> CommandError {
    CommandError::from(anclav_app::AppError::at("open the secret store", e))
}

const fn state(s: StoreState) -> &'static str {
    match s {
        StoreState::Ready => "ready",
        StoreState::Locked => "locked",
        StoreState::SignedOut => "signedOut",
        StoreState::NoProgram => "noProgram",
    }
}

pub fn view(core: &Core) -> CommandResult<SecretStoreView> {
    let chosen = core.settings()?.secrets;
    let stores = StoreKind::ALL
        .into_iter()
        .map(|kind| {
            let status = core
                .vault
                .open(&SecretStoreSettings {
                    kind,
                    ..chosen.clone()
                })
                .status();
            StoreRow {
                kind: kind.as_str(),
                version: status.version,
                state: state(status.state),
            }
        })
        .collect();
    let master_key_backend = (chosen.kind == StoreKind::Keychain).then(|| {
        if core.vault.has_ram_master_key() { "dpapi" } else { core.vault.active_master_key_backend().as_str() }
    });
    Ok(SecretStoreView {
        chosen: place(&chosen),
        stores,
        master_key_backend,
    })
}

#[tauri::command]
pub async fn secret_store(app: AppHandle) -> CommandResult<SecretStoreView> {
    off_main::run(app, |_, shared| view(&shared.core)).await
}

/// Unlocks a store (`kind`, at the places chosen now); Bitwarden with `password`,
/// used for this call only.
#[tauri::command]
pub async fn unlock_secret_store(
    app: AppHandle,
    kind: String,
    password: Option<String>,
) -> CommandResult<SecretStoreView> {
    let password = password.map(Zeroizing::new);
    off_main::run(app, move |_, shared| {
        let core = &shared.core;
        let chosen = SecretStoreSettings {
            kind: kind.parse().map_err(CommandError::internal)?,
            ..core.settings()?.secrets
        };
        core.vault
            .open(&chosen)
            .unlock(password.as_deref().map(String::as_str))
            .map_err(|e| CommandError::from(anclav_app::AppError::at("unlock the secret store", e)))?;
        view(core)
    })
    .await
}

/// What the store in use keeps, by profile and server: the list a move goes through.
#[tauri::command]
pub async fn secrets_to_move_list(app: AppHandle) -> CommandResult<Vec<MoveRow>> {
    off_main::run(app, |_, shared| {
        let core = &shared.core;
        Ok(secrets_to_move(
            &core.profiles,
            &core.servers,
            &core.proxies,
            &*core.vault.current().map_err(store_failure)?,
        )?
        .into_iter()
        .map(|i| MoveRow {
            key: i.key.to_string(),
            server: matches!(i.key, MoveKey::Server(_)),
            proxy: matches!(i.key, MoveKey::Proxy(_)),
            name: i.name,
        })
        .collect())
    })
    .await
}

/// Moves every secret to `to` and makes it the store in use; nothing moves, and
/// the store in use stays, when anything fails.
#[tauri::command]
pub async fn move_secrets_to(app: AppHandle, to: Place) -> CommandResult<MoveDone> {
    off_main::run(app, move |app, shared| {
        let core = &shared.core;
        let current = core.settings()?.secrets;
        let chosen = settings_of(to, current.master_key_backend)?;
        if !chosen.elsewhere_than(&current) {
            return Ok(MoveDone {
                moved: 0,
                left_in_old: 0,
                shared_items: false,
                lost: 0,
                view: view(core)?,
            });
        }
        // 1Password may wait for the person's approval here: before the lock,
        // which keeps every process's secret writes out (W23-11).
        let chosen = core.vault.pinned(chosen).map_err(store_failure)?;
        let _held = core.vault.hold_writes()?;
        // Under the lock, what is moved is what was chosen from.
        if core.settings()?.secrets != current {
            return Err(CommandError::new(Code::SecretsBusy));
        }
        let target = Arc::new(core.vault.open(&chosen));
        let from = core.vault.current().map_err(store_failure)?;
        let items = secrets_to_move(&core.profiles, &core.servers, &core.proxies, &*from)?;
        let done = move_secrets(
            &*from,
            &*target,
            &items,
            || core.vault.switch(&chosen, Arc::clone(&target)),
            |key, step| {
                let step = match step {
                    MoveStep::Copying => "copying",
                    MoveStep::Copied => "copied",
                    MoveStep::Failed => "failed",
                    MoveStep::Undone => "undone",
                };
                let _ = app.emit_to(
                    crate::window::MAIN,
                    MOVE_EVENT,
                    MoveEvent {
                        key: key.to_string(),
                        step,
                    },
                );
            },
        )?;
        Ok(MoveDone {
            moved: done.moved,
            left_in_old: done.left_in_old.len(),
            shared_items: done.shared_items,
            lost: done.lost.len(),
            view: view(core)?,
        })
    })
    .await
}

fn recovery_error(e: anclav_app::AdapterError) -> CommandError {
    if let Some(err) = e.downcast_ref::<anclav_store_fs::RecoveryKeyError>() {
        let why = match err {
            anclav_store_fs::RecoveryKeyError::InvalidFormat => "invalidFormat",
            anclav_store_fs::RecoveryKeyError::InvalidChecksum => "invalidChecksum",
            anclav_store_fs::RecoveryKeyError::VaultMismatch => "vaultMismatch",
            anclav_store_fs::RecoveryKeyError::UnsupportedStore => "unsupportedStore",
        };
        return CommandError::new(Code::RecoveryKey).with("why", why);
    }
    store_failure(e)
}

/// Exports the active `LocalVault` master key as a verifiable Crockford Base32 recovery key.
#[tauri::command]
pub async fn export_vault_recovery_key(app: AppHandle) -> CommandResult<String> {
    off_main::run(app, |_, shared| {
        shared.core.prepare_secrets();
        let key = shared.core.vault.export_recovery_key().map_err(recovery_error)?;
        Ok(key.as_str().to_owned())
    })
    .await
}

/// Copies the active `LocalVault` recovery key to the clipboard with 30s auto-clear.
#[tauri::command]
pub async fn copy_vault_recovery_key(app: AppHandle) -> CommandResult<()> {
    off_main::run(app, |app, shared| {
        shared.core.prepare_secrets();
        let key = shared.core.vault.export_recovery_key().map_err(recovery_error)?;
        crate::clipboard::write_ephemeral(app, key, crate::clipboard::SECRET_CLIPBOARD_TTL)
    })
    .await
}

/// Verifies `key` against `vault.enc` (if present) and restores it into macOS Keychain.
#[tauri::command]
pub async fn restore_vault_recovery_key(app: AppHandle, key: String) -> CommandResult<()> {
    let key = Zeroizing::new(key);
    off_main::run(app, move |_, shared| {
        #[cfg(feature = "headless-daemon")]
        if shared.core.vault.is_ram_master_key() {
            use crate::headless_daemon::host_actions::{save_vault_master_key, sync_restored_vault_key};
            shared.core.vault.restore_from_recovery_key_with(key.as_str(), |raw| {
                save_vault_master_key(raw)?;
                sync_restored_vault_key(Zeroizing::new(*raw));
                Ok(())
            }).map_err(recovery_error)?;
            return Ok(());
        }
        shared.core.vault.restore_from_recovery_key(key.as_str()).map_err(recovery_error)
    })
    .await
}

/// Switches where the local vault (`vault.enc`) keeps its master key (`"keyfile"` or `"keychain"`).
#[tauri::command]
pub async fn set_master_key_backend(app: AppHandle, backend: String) -> CommandResult<SecretStoreView> {
    let target = backend
        .parse::<MasterKeyBackend>()
        .map_err(CommandError::internal)?;
    off_main::run(app, move |_, shared| {
        shared
            .core
            .vault
            .set_master_key_backend(target)
            .map_err(store_failure)?;
        view(&shared.core)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inactive_external_store_uses_current_default_place_while_active_keeps_custom() {
        let mut s = SecretStoreSettings {
            kind: StoreKind::Keychain,
            onepassword_vault: "OldName".into(),
            bitwarden_folder: "OldName".into(),
            bitwarden_collection: Some("col-1".into()),
            ..SecretStoreSettings::default()
        };
        let p = place(&s);
        assert_eq!(p.onepassword_vault, DEFAULT_PLACE);
        assert_eq!(p.bitwarden_folder, DEFAULT_PLACE);
        assert_eq!(p.bitwarden_collection, None);

        s.kind = StoreKind::Bitwarden;
        let active = place(&s);
        assert_eq!(active.bitwarden_folder, "OldName");
        assert_eq!(active.bitwarden_collection.as_deref(), Some("col-1"));
        assert_eq!(active.onepassword_vault, DEFAULT_PLACE);
    }
}
