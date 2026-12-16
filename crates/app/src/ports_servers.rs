//! The person's servers (ADR 0019): where they are kept, the keys the app made
//! for them, and reaching them.

use std::path::{Path, PathBuf};

use anclav_domain::{
    Arch, KeyName, PartVersion, PrivateKey, PublicKey, Server, ServerHop, ServerId, ServerSecrets, Sha256Hex,
};
use thiserror::Error;

use super::PortResult;

pub trait ServerStore {
    fn list(&self) -> PortResult<Vec<Server>>;
    /// Keeps `server` in place of the one with its id, or as a new one.
    fn save(&self, server: &Server) -> PortResult<()>;
    fn delete(&self, id: &ServerId) -> PortResult<()>;
}

/// What is secret of the servers (a key the app made, the route's password or
/// keys): only in the system's secret store, never in a file.
pub trait ServerVault {
    /// Empty when nothing is kept.
    fn get(&self, id: &ServerId) -> PortResult<ServerSecrets>;
    /// Keeps `secrets` in place of what was kept; empty ones remove it.
    fn set(&self, id: &ServerId, secrets: &ServerSecrets) -> PortResult<()>;
}

/// Shared, as a composition root hands one store to several adapters.
impl<T: ServerVault + ?Sized> ServerVault for std::sync::Arc<T> {
    fn get(&self, id: &ServerId) -> PortResult<ServerSecrets> {
        (**self).get(id)
    }
    fn set(&self, id: &ServerId, secrets: &ServerSecrets) -> PortResult<()> {
        (**self).set(id, secrets)
    }
}

/// A server's host key as pinned at its first connection: what the person
/// compares with what their server says (`ssh-keygen -lf` there).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostKey {
    /// `ssh-ed25519`, `ecdsa-sha2-nistp256`, …
    pub kind: String,
    /// `SHA256:` and the key's digest in unpadded base64, as OpenSSH shows it.
    pub fingerprint: String,
}

/// A key pair made for a server.
#[derive(Debug, Clone)]
pub struct NewKey {
    pub private: PrivateKey,
    pub public: PublicKey,
}

/// What a command run on a server gave back.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ran {
    /// Its exit code; `None` when a signal ended it.
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: String,
}

/// What an adapter reports when it could not reach or log in to a server: which
/// part of the way failed, in ssh's (or the route's) words. The server's check
/// records it instead of failing.
#[derive(Debug, Error)]
#[error("{reason}")]
pub struct Unreached {
    pub hop: ServerHop,
    pub reason: String,
}

/// One connection per server, kept open between calls.
pub trait RemoteHost {
    /// Key pairs in the person's `~/.ssh` to choose from: their names, never
    /// their contents.
    fn own_keys(&self) -> PortResult<Vec<KeyName>>;
    /// The single validated OpenSSH public key line for `~/.ssh/<name>.pub`,
    /// used when creating the dedicated `anclav` user from a `root` login.
    fn own_public_key(&self, _name: &KeyName) -> PortResult<String> {
        Err("reading ~/.ssh public keys is not supported by this remote host".into())
    }
    /// A new ed25519 key pair, made in memory.
    fn new_key(&self) -> PortResult<NewKey>;
    /// Opens the server's connection with what is secret of it (its key's
    /// private half, its route's password or keys), which the adapter keeps in
    /// memory to open it again the same way. A server with a route is reached
    /// only through it; not getting in is [`Unreached`].
    fn connect(&self, server: &Server, secrets: &ServerSecrets) -> PortResult<()>;
    /// Runs `command` through the server's shell with `stdin` on its input
    /// (where secrets go, never on a command line), on the connection
    /// [`RemoteHost::connect`] opened.
    fn exec(&self, server: &Server, command: &str, stdin: &[u8]) -> PortResult<Ran>;
    /// Copies `local` to `remote` and checks there that its sha256 is `sha256`
    /// (lowercase hex); a copy that differs is removed and refused. `sent` is
    /// told the bytes sent so far as they go.
    fn upload(
        &self,
        server: &Server,
        local: &Path,
        remote: &str,
        sha256: &str,
        sent: &mut dyn FnMut(u64),
    ) -> PortResult<()>;
    /// Makes the server's UNIX socket `remote` reachable at `local` here, for
    /// as long as the connection lasts.
    fn forward(&self, server: &Server, local: &Path, remote: &str) -> PortResult<()>;
    /// Closes the server's connection (and its key's agent), if open.
    fn disconnect(&self, id: &ServerId) -> PortResult<()>;
    /// The server's host key pinned at its first connection; `None` before it.
    fn host_key(&self, id: &ServerId) -> PortResult<Option<HostKey>>;
    /// Removes the server's pinned host key so the next connection pins a new one.
    fn forget_host_key(&self, id: &ServerId) -> PortResult<()> {
        let _ = id;
        Ok(())
    }
}

/// A remote part this app carries for one architecture: the tarball and what
/// its manifest says of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalPart {
    pub version: PartVersion,
    pub path: PathBuf,
    pub sha256: Sha256Hex,
    pub size: u64,
}

/// The remote parts that came with the app (ADR 0019, Phase 2).
pub trait ServerParts {
    /// The part for `arch`; `None` when this build carries none for it.
    fn part(&self, arch: Arch) -> PortResult<Option<LocalPart>>;
}
