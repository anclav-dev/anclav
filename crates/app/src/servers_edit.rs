//! Editing an existing server's name, SSH endpoint, user, or authentication key.
//!
//! Rename-only edits and re-saving the same `~/.ssh` key keep the active
//! connection, health facts, and pinned host key intact. Changing the endpoint
//! (`host` or `port`) or login `user` is refused while profiles live on the
//! server or use it as their entry hop; once saved, connection changes disconnect and mark the server
//! unchecked, and endpoint changes drop the stale `known_hosts` entry and
//! cached architecture so the next check pins the new server cleanly.

use std::num::NonZeroU16;

use anclav_domain::{
    EntryOverride, EntryRoute, KeyName, Server, ServerError, ServerHealth, ServerHost, ServerId, ServerKey,
    ServerName, ServerUser,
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
    /// Updates an existing server's metadata, connection details, or SSH key
    /// (`default_entry`: the settings' default entry, which may be this server).
    pub fn update(
        &self,
        id: &ServerId,
        update: UpdateServer,
        default_entry: &EntryRoute,
    ) -> Result<Server, AppError> {
        let server = self.get(id)?;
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
            self.refuse_entry_use(&server, default_entry)?;
        }

        let prepared_key = match requested_key {
            KeyPlan::Keep => PreparedKey::Keep,
            KeyPlan::Own(file) => PreparedKey::Own(file),
            KeyPlan::Generate => PreparedKey::Generated(self.remote.new_key().step("make a key")?),
        };
        let key_changed = !matches!(prepared_key, PreparedKey::Keep);
        let conn_changed = endpoint_changed || user_changed || key_changed;

        let mut vault_rollback = None;
        let mut key = None;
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
                key = Some(ServerKey::Own(file));
            }
            PreparedKey::Generated(made) => {
                let old_secrets = self.vault.get(id).step("read the server's secrets")?;
                let mut next_secrets = old_secrets.clone();
                next_secrets.key = Some(made.private);
                self.vault
                    .set(id, &next_secrets)
                    .step("keep the server's secrets in the Keychain")?;
                vault_rollback = Some(old_secrets);
                key = Some(ServerKey::Keychain(made.public));
            }
        }

        // Only what this edit sets, on the server as kept now: a route or check
        // saved meanwhile by another window or process stays.
        let saved = self.change(id, |server| {
            if let Some(key) = &key {
                server.key = key.clone();
            }
            if conn_changed {
                server.health = ServerHealth::Unchecked;
            }
            if endpoint_changed {
                server.arch = None;
                // Another address: its host key is pinned and confirmed anew.
                server.host_key_confirmed = None;
            }
            server.name = name.clone();
            server.host = host.clone();
            server.port = port;
            server.user = user.clone();
        });
        let server = match saved {
            Ok(server) => server,
            Err(err) => {
                if let Some(old_secrets) = vault_rollback {
                    let _ = self.vault.set(id, &old_secrets);
                }
                return Err(err);
            }
        };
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

impl<P: ProfileStore, S: ServerStore, R: RemoteHost, K: ServerVault> ServersService<'_, P, S, R, K> {
    /// [`AppError::ServerIsEntry`] while `server` is a profile's SSH entry hop,
    /// its own or the default one every inheriting profile takes.
    pub(crate) fn refuse_entry_use(
        &self,
        server: &Server,
        default_entry: &EntryRoute,
    ) -> Result<(), AppError> {
        let is_server = |route: &EntryRoute| matches!(route, EntryRoute::SshServer { server_id } if server_id == &server.id);
        let profiles: Vec<String> = self
            .profiles
            .list()
            .step("read the profiles")?
            .into_iter()
            .filter(|p| matches!(&p.entry, EntryOverride::Custom(route) if is_server(route)))
            .map(|p| p.name)
            .collect();
        let default = is_server(default_entry);
        if default || !profiles.is_empty() {
            return Err(AppError::ServerIsEntry {
                server: server.name.to_string(),
                profiles,
                default,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "servers_edit_tests.rs"]
mod tests;
