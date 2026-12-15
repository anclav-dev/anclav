//! The person's servers (ADR 0019): add one, check what it can do, place new
//! profiles there, remove it.

use std::num::NonZeroU16;

use anclav_domain::{
    EncryptionError, Exit, KeyName, Location, ProfileSecrets, Server, ServerError, ServerFacts, ServerHealth,
    ServerHop, ServerHost, ServerId, ServerKey, ServerMode, ServerName, ServerSecrets, ServerUser, VaultId,
    check_route, probe,
};
use rand::Rng;

use crate::error::{AppError, StepExt};
use crate::ports::{
    HostKey, PortResult, ProfileStore, RemoteHost, SecretVault, ServerStore, ServerVault, Unreached,
};
use crate::profiles::{NewProfileOptions, ProfileService};

/// Shared, as a composition root hands one secret store to several adapters.
impl<T: SecretVault + ?Sized> SecretVault for std::sync::Arc<T> {
    fn get(&self, key: &VaultId) -> PortResult<ProfileSecrets> {
        (**self).get(key)
    }
    fn set(&self, key: &VaultId, secrets: &ProfileSecrets) -> PortResult<()> {
        (**self).set(key, secrets)
    }
    fn keys(&self) -> PortResult<Vec<VaultId>> {
        (**self).keys()
    }
}

impl<S: ProfileStore, H: crate::ports::HostInfo, V: SecretVault> ProfileService<'_, S, H, V> {
    /// Creates an encrypted profile on a server (`Location::Server`), validating
    /// `gocryptfs` + `/dev/fuse`, generating a 32-byte random `DiskKey`, and saving
    /// the vault item and profile atomically (rolling back on failure).
    pub fn create_encrypted_on_server(
        &self,
        name: &str,
        device: anclav_domain::Device,
        resources: anclav_domain::Resources,
        location: Location,
        folder: Option<anclav_domain::FolderId>,
        servers: &impl ServerStore,
    ) -> Result<anclav_domain::Profile, AppError> {
        self.create_encrypted_on_server_with_persona(
            name, device, resources, location, folder, false, servers,
        )
    }

    /// As [`Self::create_encrypted_on_server`], opting in or out of the isolated device-identity module.
    #[expect(
        clippy::too_many_arguments,
        reason = "profile creation on an encrypted server"
    )]
    pub fn create_encrypted_on_server_with_persona(
        &self,
        name: &str,
        device: anclav_domain::Device,
        resources: anclav_domain::Resources,
        location: Location,
        folder: Option<anclav_domain::FolderId>,
        persona_enabled: bool,
        servers: &impl ServerStore,
    ) -> Result<anclav_domain::Profile, AppError> {
        self.create_encrypted_on_server_with_options(
            name,
            device,
            resources,
            location,
            folder,
            NewProfileOptions {
                persona_enabled,
                ..NewProfileOptions::default()
            },
            servers,
        )
    }

    /// As [`Self::create_encrypted_on_server`], setting optional module toggles on creation.
    #[expect(
        clippy::too_many_arguments,
        reason = "profile creation on an encrypted server"
    )]
    pub fn create_encrypted_on_server_with_options(
        &self,
        name: &str,
        device: anclav_domain::Device,
        resources: anclav_domain::Resources,
        location: Location,
        folder: Option<anclav_domain::FolderId>,
        options: NewProfileOptions,
        servers: &impl ServerStore,
    ) -> Result<anclav_domain::Profile, AppError> {
        verify_encrypted_location(&location, servers)?;
        self.create_inner(name, device, resources, location, folder, true, options)
    }
}

/// Ensures `location` points to a usable server that has `gocryptfs` + `/dev/fuse`.
pub(crate) fn verify_encrypted_location(
    location: &Location,
    servers: &impl ServerStore,
) -> Result<(), AppError> {
    let Location::Server(sid) = location else {
        return Err(EncryptionError::LocalUnsupported.into());
    };
    let server = servers
        .list()
        .step("read the servers")?
        .into_iter()
        .find(|s| &s.id == sid)
        .ok_or_else(|| AppError::ServerNotFound(sid.clone()))?;
    ensure_server_encryption(&server)
}

/// Ensures `server` passed its check, is not `root`, supports KVM microVMs, and has `gocryptfs` + `/dev/fuse`.
pub(crate) fn ensure_server_encryption(server: &Server) -> Result<(), AppError> {
    if server.is_root() || !server.usable() {
        return Err(AppError::ServerUnusable(server.name.to_string()));
    }
    if !server.supports(ServerMode::MicroVm) {
        return Err(AppError::DirectHostUnsupported {
            feature: "disk encryption",
        });
    }
    let has_gocryptfs = matches!(
        &server.health,
        ServerHealth::Checked { facts } if facts.gocryptfs
    );
    if !has_gocryptfs {
        return Err(EncryptionError::ServerNoGocryptfs(server.name.to_string()).into());
    }
    Ok(())
}

/// How the app is to log in to a new server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyChoice {
    /// A key pair of the person's in `~/.ssh`, by name.
    Own(String),
    /// A new key kept only in the Keychain.
    Generate,
}

/// A server as the person typed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewServer {
    /// Empty: the host.
    pub name: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub key: KeyChoice,
    /// How to reach it, chosen before the first connection: `System` is
    /// directly.
    pub route: Exit,
}

#[derive(Debug)]
pub struct ServersService<'a, P, S, R, K> {
    pub profiles: &'a P,
    pub servers: &'a S,
    pub remote: &'a R,
    pub vault: &'a K,
}

impl<P: ProfileStore, S: ServerStore, R: RemoteHost, K: ServerVault> ServersService<'_, P, S, R, K> {
    pub fn list(&self) -> Result<Vec<Server>, AppError> {
        self.servers.list().step("read the servers")
    }

    pub fn get(&self, id: &ServerId) -> Result<Server, AppError> {
        self.list()?
            .into_iter()
            .find(|s| &s.id == id)
            .ok_or_else(|| AppError::ServerNotFound(id.clone()))
    }

    /// The host key pinned at the server's first connection, to compare with
    /// what the server says of itself; `None` before it.
    pub fn host_key(&self, id: &ServerId) -> Result<Option<HostKey>, AppError> {
        self.remote.host_key(id).step("read the server's host key")
    }

    /// Key pairs in `~/.ssh` the person may choose for a new server.
    pub fn own_keys(&self) -> Result<Vec<KeyName>, AppError> {
        self.remote.own_keys().step("list the keys in ~/.ssh")
    }

    /// Keeps a new server, not checked yet: a key made for it must first be put
    /// in the server's `authorized_keys` (its public half is in the result).
    pub fn add(&self, new: NewServer, rng: &mut impl Rng) -> Result<Server, AppError> {
        let host = ServerHost::try_from(new.host.trim())?;
        let name = match new.name.trim() {
            "" => host.as_str(),
            typed => typed,
        };
        let name = ServerName::try_from(name)?;
        let user = ServerUser::try_from(new.user.trim())?;
        let port = NonZeroU16::new(new.port).ok_or(ServerError::Port)?;
        let (route, route_secrets) = new.route.split();
        check_route(&route)?;
        let id = ServerId::generate(rng);
        let mut secrets = ServerSecrets {
            key: None,
            route: route_secrets,
        };
        let key = match new.key {
            KeyChoice::Own(file) => ServerKey::Own(KeyName::try_from(file)?),
            KeyChoice::Generate => {
                let made = self.remote.new_key().step("make a key")?;
                secrets.key = Some(made.private);
                ServerKey::Keychain(made.public)
            }
        };
        self.vault
            .set(&id, &secrets)
            .step("keep the server's secrets in the Keychain")?;
        let mut server = Server::new(id, name, host, port, user, key);
        server.route = route;
        self.servers.save(&server).step("save the server")?;
        Ok(server)
    }

    /// The server's route with its secrets (a page's empty password field keeps
    /// the kept one).
    pub fn route(&self, id: &ServerId) -> Result<Exit, AppError> {
        let server = self.get(id)?;
        let secrets = self.vault.get(id).step("read the server's secrets")?;
        server
            .route
            .join(secrets.route)
            .map_err(|source| AppError::Route {
                id: id.clone(),
                source,
            })
    }

    /// Another way to reach the server: its connection closes, the next one
    /// goes the new way. The server is to be checked again.
    pub fn set_route(&self, id: &ServerId, route: &Exit) -> Result<Server, AppError> {
        let mut server = self.get(id)?;
        let (public, route_secrets) = route.split();
        check_route(&public)?;
        self.remote.disconnect(id).step("close the connection")?;
        let mut secrets = self.vault.get(id).step("read the server's secrets")?;
        secrets.route = route_secrets;
        self.vault
            .set(id, &secrets)
            .step("keep the server's secrets in the Keychain")?;
        server.route = public;
        server.health = ServerHealth::Unchecked;
        self.servers.save(&server).step("save the server")?;
        Ok(server)
    }

    /// Logs in and reads what the server can do; the result is kept with it.
    /// Not getting in is a result too (its health says why), not an error.
    pub fn check(&self, id: &ServerId) -> Result<Server, AppError> {
        let mut server = self.get(id)?;
        let secrets = self.vault.get(id).step("read the server's secrets")?;
        let probed = self.remote.connect(&server, &secrets).and_then(|()| {
            self.remote
                .exec(&server, "sh -s", probe(server.folder.as_ref()).as_bytes())
        });
        server.health = match probed {
            Ok(ran) if ran.code == Some(0) => ServerHealth::Checked {
                facts: ServerFacts::parse(&String::from_utf8_lossy(&ran.stdout)),
            },
            Ok(ran) => ServerHealth::Unreachable {
                hop: ServerHop::Server,
                reason: ran.stderr.trim().to_owned(),
            },
            Err(e) => match e.downcast::<Unreached>() {
                Ok(why) => ServerHealth::Unreachable {
                    hop: why.hop,
                    reason: why.reason,
                },
                Err(e) => return Err(e).step("check the server"),
            },
        };
        if let ServerHealth::Checked { facts } = &server.health {
            server.arch = facts.arch();
        }
        self.servers.save(&server).step("save the server")?;
        Ok(server)
    }

    /// Whether machines that ran start again after the server rebooted.
    pub fn set_auto_start(&self, id: &ServerId, on: bool) -> Result<Server, AppError> {
        let mut server = self.get(id)?;
        server.auto_start = on;
        self.servers.save(&server).step("save the server")?;
        Ok(server)
    }

    /// Where a new profile on server `id` lives using its default mode (`MicroVm`
    /// on KVM servers, `DirectHost` on non-KVM VPS). Enforces `1 VPS = 1 profile`
    /// whenever `DirectHost` is involved (ADR 0032).
    pub fn place(&self, id: &ServerId) -> Result<Location, AppError> {
        let (location, _) = self.place_with_mode(id, None)?;
        Ok(location)
    }

    /// Resolves `(Location, ServerMode)` for a new profile on server `id`.
    /// - `requested == None` picks `server.default_mode()` (`MicroVm` when KVM works, `DirectHost` otherwise).
    /// - `requested == Some(mode)` verifies the server supports `mode`.
    /// - Enforces the strict `1 VPS = 1 profile` invariant for `DirectHost` (no second profile
    ///   and no mixing `DirectHost` with `MicroVm` on the same VPS).
    pub fn place_with_mode(
        &self,
        id: &ServerId,
        requested: Option<ServerMode>,
    ) -> Result<(Location, ServerMode), AppError> {
        let server = self.get(id)?;
        if server.is_root() || !server.usable() {
            return Err(AppError::ServerUnusable(server.name.to_string()));
        }
        let mode = match requested {
            Some(m) if server.supports(m) => m,
            Some(_) => return Err(AppError::ServerUnusable(server.name.to_string())),
            None => server
                .default_mode()
                .ok_or_else(|| AppError::ServerUnusable(server.name.to_string()))?,
        };
        let existing: Vec<_> = self
            .profiles
            .list()
            .step("read the profiles")?
            .into_iter()
            .filter(|p| p.location.server() == Some(&server.id))
            .collect();
        if mode.is_direct_host() {
            if let Some(first) = existing.first() {
                return Err(AppError::ServerDirectHostLimit {
                    server: server.name.to_string(),
                    existing: first.name.clone(),
                });
            }
        } else if let Some(direct) = existing.iter().find(|p| p.is_direct_host()) {
            return Err(AppError::ServerDirectHostLimit {
                server: server.name.to_string(),
                existing: direct.name.clone(),
            });
        }
        Ok((Location::Server(server.id), mode))
    }

    /// Like [`Self::place`], also requiring `gocryptfs` and `/dev/fuse` from
    /// the server's last check (ADR 0019, Phase 5a; `MicroVm` only).
    pub fn place_encrypted(&self, id: &ServerId) -> Result<Location, AppError> {
        let server = self.get(id)?;
        ensure_server_encryption(&server)?;
        let (location, _) = self.place_with_mode(id, Some(ServerMode::MicroVm))?;
        Ok(location)
    }

    /// Forgets the server: its connection, its secrets, its record. Refused
    /// while profiles live there.
    pub fn remove(&self, id: &ServerId) -> Result<(), AppError> {
        let server = self.get(id)?;
        self.refuse_in_use(&server)?;
        self.remote.disconnect(id).step("close the connection")?;
        self.vault
            .set(id, &ServerSecrets::default())
            .step("remove the server's secrets from the Keychain")?;
        self.servers.delete(id).step("delete the server")
    }

    /// [`AppError::ServerInUse`] while profiles live on `server`.
    pub(crate) fn refuse_in_use(&self, server: &Server) -> Result<(), AppError> {
        let id = &server.id;
        let there: Vec<String> = self
            .profiles
            .list()
            .step("read the profiles")?
            .into_iter()
            .filter(|p| p.location.server() == Some(id))
            .map(|p| p.name)
            .collect();
        if !there.is_empty() {
            return Err(AppError::ServerInUse {
                server: server.name.to_string(),
                profiles: there,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "servers_tests.rs"]
mod tests;
