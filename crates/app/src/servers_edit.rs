//! Editing an existing server's name, SSH endpoint, user, or authentication key.
//!
//! Rename-only edits and re-saving the same `~/.ssh` key keep the active
//! connection, health facts, and pinned host key intact. Changing the endpoint
//! (`host` or `port`) or login `user` is refused while profiles live on the
//! server; once saved, connection changes disconnect and mark the server
//! unchecked, and endpoint changes drop the stale `known_hosts` entry and
//! cached architecture so the next check pins the new server cleanly.

use std::num::NonZeroU16;

use anclav_domain::{
    KeyName, Server, ServerError, ServerHealth, ServerHost, ServerId, ServerKey, ServerName, ServerUser,
};

use crate::error::{AppError, StepExt};
use crate::ports::{NewKey, ProfileStore, RemoteHost, ServerStore, ServerVault};
use crate::servers::{KeyChoice, ServersService};

/// Editable fields of an existing server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateServer {
    /// Empty falls back to `host`.
    pub name: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    /// `None` keeps the existing authentication key and vault private key untouched.
    pub key: Option<KeyChoice>,
}

enum KeyPlan {
    Keep,
    Own(KeyName),
    Generate,
}

enum PreparedKey {
    Keep,
    Own(KeyName),
    Generated(NewKey),
}

impl<P: ProfileStore, S: ServerStore, R: RemoteHost, K: ServerVault> ServersService<'_, P, S, R, K> {
    /// Updates an existing server's metadata, connection details, or SSH key.
    pub fn update(&self, id: &ServerId, update: UpdateServer) -> Result<Server, AppError> {
        let mut server = self.get(id)?;
        let host = ServerHost::try_from(update.host.trim())?;
        let name = match update.name.trim() {
            "" => host.as_str(),
            typed => typed,
        };
        let name = ServerName::try_from(name)?;
        let user = ServerUser::try_from(update.user.trim())?;
        let port = NonZeroU16::new(update.port).ok_or(ServerError::Port)?;

        let endpoint_changed = host != server.host || port != server.port;
        let user_changed = user != server.user;
        let requested_key = match update.key {
            None => KeyPlan::Keep,
            Some(KeyChoice::Own(file)) => {
                let key_name = KeyName::try_from(file)?;
                if matches!(&server.key, ServerKey::Own(existing) if existing == &key_name) {
                    KeyPlan::Keep
                } else {
                    KeyPlan::Own(key_name)
                }
            }
            Some(KeyChoice::Generate) => KeyPlan::Generate,
        };
        if endpoint_changed || user_changed {
            self.refuse_in_use(&server)?;
        }

        let prepared_key = match requested_key {
            KeyPlan::Keep => PreparedKey::Keep,
            KeyPlan::Own(file) => PreparedKey::Own(file),
            KeyPlan::Generate => PreparedKey::Generated(self.remote.new_key().step("make a key")?),
        };
        let key_changed = !matches!(prepared_key, PreparedKey::Keep);
        let conn_changed = endpoint_changed || user_changed || key_changed;

        let mut vault_rollback = None;
        match prepared_key {
            PreparedKey::Keep => {}
            PreparedKey::Own(file) => {
                let old_secrets = self.vault.get(id).step("read the server's secrets")?;
                let mut next_secrets = old_secrets.clone();
                if next_secrets.key.take().is_some() {
                    self.vault
                        .set(id, &next_secrets)
                        .step("keep the server's secrets in the Keychain")?;
                    vault_rollback = Some(old_secrets);
                }
                server.key = ServerKey::Own(file);
            }
            PreparedKey::Generated(made) => {
                let old_secrets = self.vault.get(id).step("read the server's secrets")?;
                let mut next_secrets = old_secrets.clone();
                next_secrets.key = Some(made.private);
                self.vault
                    .set(id, &next_secrets)
                    .step("keep the server's secrets in the Keychain")?;
                vault_rollback = Some(old_secrets);
                server.key = ServerKey::Keychain(made.public);
            }
        }

        if conn_changed {
            server.health = ServerHealth::Unchecked;
        }
        if endpoint_changed {
            server.arch = None;
        }
        server.name = name;
        server.host = host;
        server.port = port;
        server.user = user;

        if let Err(err) = self.servers.save(&server).step("save the server") {
            if let Some(old_secrets) = vault_rollback {
                let _ = self.vault.set(id, &old_secrets);
            }
            return Err(err);
        }
        if conn_changed {
            self.remote.disconnect(id).step("close the connection")?;
        }
        if endpoint_changed {
            self.remote
                .forget_host_key(id)
                .step("forget the server's host key")?;
        }
        Ok(server)
    }
}

#[cfg(test)]
#[path = "servers_edit_tests.rs"]
mod tests;
