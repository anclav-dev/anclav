//! Moving every secret of a data directory, the profiles' and the servers', from
//! one secret store to another without losing any (ADR 0021).

use anclav_domain::{ProfileSecrets, ProxyId, ProxySecrets, ServerId, ServerSecrets, VaultId};

use crate::error::{AdapterError, AppError, StepExt};
use crate::ports::{ProfileStore, ProxyStore, ProxyVault, SecretVault, ServerStore, ServerVault};
use crate::secret_store::SecretStore;

/// Whose secrets: a profile's (by its vault key), a server's, or a saved proxy's.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum MoveKey {
    Profile(VaultId),
    Server(ServerId),
    Proxy(ProxyId),
}

impl std::fmt::Display for MoveKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Profile(key) => write!(f, "{key}"),
            Self::Server(id) => write!(f, "server-{id}"),
            Self::Proxy(id) => write!(f, "proxy-{id}"),
        }
    }
}

/// One profile's or server's secrets to move, with its name when one owns them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveItem {
    pub key: MoveKey,
    pub name: Option<String>,
}

/// Where a move stands, item by item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveStep {
    Copying,
    Copied,
    Failed,
    /// Taken back out of the new store after a failure.
    Undone,
}

/// What a move that succeeded left behind.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Moved {
    pub moved: usize,
    /// Copied and in use from the new store, yet still in the old one: removing
    /// them there failed, or stopped (`shared_items`).
    pub left_in_old: Vec<MoveKey>,
    /// Removing an old copy removed the new one too (the two stores were one
    /// place under two names): it was written again and nothing more removed.
    pub shared_items: bool,
    /// Writing such a copy again failed: these secrets are in neither store now.
    pub lost: Vec<MoveKey>,
}

/// The secrets of one item, either kind.
#[derive(Debug, PartialEq, Eq)]
enum Kept {
    Profile(Box<ProfileSecrets>),
    Server(ServerSecrets),
    Proxy(ProxySecrets),
}

fn read(v: &(impl SecretVault + ServerVault + ProxyVault), key: &MoveKey) -> Result<Kept, AdapterError> {
    Ok(match key {
        MoveKey::Profile(k) => Kept::Profile(Box::new(SecretVault::get(v, k)?)),
        MoveKey::Server(id) => Kept::Server(ServerVault::get(v, id)?),
        MoveKey::Proxy(id) => Kept::Proxy(ProxyVault::get(v, id)?),
    })
}

fn write(
    v: &(impl SecretVault + ServerVault + ProxyVault),
    key: &MoveKey,
    kept: &Kept,
) -> Result<(), AdapterError> {
    match (key, kept) {
        (MoveKey::Profile(k), Kept::Profile(s)) => SecretVault::set(v, k, s),
        (MoveKey::Server(id), Kept::Server(s)) => ServerVault::set(v, id, s),
        (MoveKey::Proxy(id), Kept::Proxy(s)) => ProxyVault::set(v, id, s),
        _ => Err("secrets of another kind".into()),
    }
}

fn empty(key: &MoveKey) -> Kept {
    match key {
        MoveKey::Profile(_) => Kept::Profile(Box::default()),
        MoveKey::Server(_) => Kept::Server(ServerSecrets::default()),
        MoveKey::Proxy(_) => Kept::Proxy(ProxySecrets::default()),
    }
}

/// What a store keeps of this data directory, named by the profiles, servers and
/// saved proxies: every profile item it lists, every server with secrets, and
/// every saved proxy with a password.
pub fn secrets_to_move(
    profiles: &impl ProfileStore,
    servers: &impl ServerStore,
    proxies: &impl ProxyStore,
    from: &(impl SecretVault + ServerVault + ProxyVault),
) -> Result<Vec<MoveItem>, AppError> {
    let known = profiles.list().step("list the profiles")?;
    let mut keys = SecretVault::keys(from).step("list the kept secrets")?;
    keys.sort();
    keys.dedup();
    let default_entry = VaultId::default_entry();
    let ip_reputation = VaultId::ip_reputation();
    let mut items: Vec<MoveItem> = keys
        .into_iter()
        .map(|key| MoveItem {
            name: if key == default_entry {
                Some("Default entry hop".to_owned())
            } else if key == ip_reputation {
                Some("IP quality API keys".to_owned())
            } else {
                known
                    .iter()
                    .find(|p| p.vault_id.as_ref() == Some(&key))
                    .map(|p| p.name.clone())
            },
            key: MoveKey::Profile(key),
        })
        .collect();
    for server in servers.list().step("list the servers")? {
        if !ServerVault::get(from, &server.id)
            .step("read the server's secrets")?
            .is_empty()
        {
            items.push(MoveItem {
                key: MoveKey::Server(server.id.clone()),
                name: Some(server.name.as_str().to_owned()),
            });
        }
    }
    for proxy in proxies.list().step("list the saved proxies")? {
        if !ProxyVault::get(from, &proxy.id)
            .step("read the proxy's password")?
            .is_empty()
        {
            let label = proxy.name.clone().unwrap_or_else(|| proxy.endpoint());
            items.push(MoveItem {
                key: MoveKey::Proxy(proxy.id),
                name: Some(label),
            });
        }
    }
    Ok(items)
}

/// Moves `items` from `from` to `to`: each is copied and read back; then `commit`
/// makes `to` the store in use; only then are they removed from `from`, each
/// checked to be still in `to` after (two names of one place share their items:
/// then what was removed is put back and nothing more is removed). Anything
/// failing before the commit puts `to` back as it was (what it kept under those
/// keys included) and leaves `from` untouched, so no secret is ever lost.
pub fn move_secrets<V: SecretStore, W: SecretStore>(
    from: &V,
    to: &W,
    items: &[MoveItem],
    commit: impl FnOnce() -> Result<(), AdapterError>,
    mut progress: impl FnMut(&MoveKey, MoveStep),
) -> Result<Moved, AppError> {
    if from.place().step("find the old store")? == to.place().step("find the new store")? {
        return Err(AppError::SamePlace);
    }
    let mut written: Vec<(&MoveKey, Kept)> = Vec::new();
    let mut copied = Vec::with_capacity(items.len());
    for item in items {
        progress(&item.key, MoveStep::Copying);
        match copy(from, to, &item.key, &mut written) {
            Ok(secrets) => copied.push(secrets),
            Err(cause) => {
                progress(&item.key, MoveStep::Failed);
                return Err(undo(to, written, cause, &mut progress));
            }
        }
        progress(&item.key, MoveStep::Copied);
    }
    if let Err(e) = commit().step("switch the secret store") {
        return Err(undo(to, written, e, &mut progress));
    }
    let mut done = Moved {
        moved: items.len(),
        ..Moved::default()
    };
    for (item, secrets) in items.iter().zip(copied) {
        if done.shared_items {
            done.left_in_old.push(item.key.clone());
            continue;
        }
        if write(from, &item.key, &empty(&item.key)).is_err() {
            done.left_in_old.push(item.key.clone());
            continue;
        }
        if read(to, &item.key).ok().as_ref() != Some(&secrets) {
            // Removing the old copy removed the new one: one place under two names.
            if write(to, &item.key, &secrets).is_ok() {
                done.left_in_old.push(item.key.clone());
            } else {
                done.lost.push(item.key.clone());
            }
            done.shared_items = true;
        }
    }
    if !done.shared_items && done.left_in_old.is_empty() && done.lost.is_empty() {
        let _ = from.finish_move_out();
    }
    Ok(done)
}

/// Copies one item's secrets and reads them back; what `to` kept under the key
/// before goes to `written` first, to be put back. The secrets copied.
fn copy<'k>(
    from: &(impl SecretVault + ServerVault + ProxyVault),
    to: &(impl SecretVault + ServerVault + ProxyVault),
    key: &'k MoveKey,
    written: &mut Vec<(&'k MoveKey, Kept)>,
) -> Result<Kept, AppError> {
    let secrets = read(from, key).step("read the secrets")?;
    let before = read(to, key).step("read the new store")?;
    written.push((key, before));
    write(to, key, &secrets).step("write the secrets")?;
    if read(to, key).step("read the secrets back")? == secrets {
        Ok(secrets)
    } else {
        Err(AppError::Adapter {
            step: "read the secrets back",
            source: "the new store did not keep them as written".into(),
        })
    }
}

fn undo(
    to: &(impl SecretVault + ServerVault + ProxyVault),
    written: Vec<(&MoveKey, Kept)>,
    cause: AppError,
    progress: &mut impl FnMut(&MoveKey, MoveStep),
) -> AppError {
    let mut unrestored = Vec::new();
    for (key, before) in written.into_iter().rev() {
        if write(to, key, &before).is_ok() {
            progress(key, MoveStep::Undone);
        } else {
            unrestored.push(key.clone());
        }
    }
    AppError::NotMoved {
        cause: Box::new(cause),
        unrestored,
    }
}

#[cfg(test)]
#[path = "secret_move_tests.rs"]
mod tests;
