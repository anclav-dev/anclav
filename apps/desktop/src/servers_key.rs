//! Adding the app's key to a server that does not take it yet (ADR 0019): the
//! person first confirms the server's host key, then picks one way in for one
//! login: one key pair of theirs in `~/.ssh`, or the account's password.
//! Nothing else is tried.
//!
//! The password's copies in this process: the page sends it in the invoke's
//! JSON body; Tauri holds that body (and its parsed `serde_json` value) by
//! reference until the command ends and frees it unwiped, which no command can
//! reach (`tauri::ipc::Request` lends the body, never gives it). The `String`
//! handed to the command is moved into a wiped buffer at once, and the core
//! and the askpass socket keep it only in wiped buffers. Core dumps are off,
//! so what is left is memory of the live process (swap, hibernation).

use anclav_app::AppError;
use anclav_domain::KeyName;
use serde::Serialize;
use crate::AppHandle;
use zeroize::Zeroizing;

use crate::error::{CommandError, CommandResult};
use crate::off_main;
use crate::servers::{ServerView, server_id, view_keyed};

/// A key pair in `~/.ssh` the person may pick to log in once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnKeyView {
    pub name: String,
    /// `ssh-ed25519`, `ssh-rsa`, …
    pub kind: String,
    /// `SHA256:…` of its public half.
    pub fingerprint: String,
    /// Its public half's comment; empty when none.
    pub comment: String,
    /// It has a passphrase: shown, but not usable for the one-time login.
    pub passphrase: bool,
}

/// The key pairs in `~/.ssh` with their fingerprints and comments (public
/// halves only), for «Log in with my SSH key».
#[tauri::command]
pub async fn own_key_infos(app: AppHandle) -> CommandResult<Vec<OwnKeyView>> {
    off_main::run(app, |_, shared| {
        Ok(shared
            .core
            .servers()
            .own_key_infos()?
            .into_iter()
            .map(|k| OwnKeyView {
                name: k.name.to_string(),
                kind: k.kind,
                fingerprint: k.fingerprint,
                comment: k.comment,
                passphrase: k.passphrase,
            })
            .collect())
    })
    .await
}

/// Keeps the person's word that the server's pinned host key, `fingerprint`
/// (the one the page showed them), is their server's.
#[tauri::command]
pub async fn confirm_server_host_key(
    app: AppHandle,
    id: String,
    fingerprint: String,
) -> CommandResult<ServerView> {
    off_main::run(app, move |_, shared| {
        let confirmed = shared
            .core
            .servers()
            .confirm_host_key(&server_id(&id)?, &fingerprint)?;
        Ok(view_keyed(&shared.core, &confirmed))
    })
    .await
}

/// Adds the app's key to the server with one login, by exactly one of
/// `password` (the account's) or `key` (a key pair's name in `~/.ssh`), then
/// checks it. Nothing keeps or logs the password.
#[tauri::command]
pub async fn add_server_key(
    app: AppHandle,
    id: String,
    password: Option<String>,
    key: Option<String>,
) -> CommandResult<ServerView> {
    let password = password.map(Zeroizing::new);
    off_main::run(app, move |app, shared| {
        shared.core.prepare_secrets();
        let sid = server_id(&id)?;
        let servers = shared.core.servers();
        let checked = match (&password, &key) {
            (Some(password), None) => servers.add_key_with_password(&sid, password)?,
            (None, Some(name)) => {
                let name = KeyName::try_from(name.as_str()).map_err(AppError::from)?;
                servers.add_key_with_own_key(&sid, &name)?
            }
            _ => return Err(CommandError::internal("a password or a key pair, one of them")),
        };
        crate::servers_autostart::observe_server(app, &checked);
        Ok(view_keyed(&shared.core, &checked))
    })
    .await
}
