//! Use cases and ports for fail-closed `Entry -> Exit` hops (ADR 0029).

use std::net::IpAddr;
use std::path::PathBuf;

use anclav_domain::{
    EntryConfig, EntryError, EntryOverride, EntryRoute, ExitSecrets, Profile, ProfileId, ProfileSecrets,
    PublicExit, ServerId, SshExit, VaultId, WireGuard, validate_entry_for_exit,
};

use crate::error::{AppError, StepExt};
use crate::ports::{PortResult, ProfileStore, ProxyStore, SecretVault};
use crate::stored::{kept, resolve_public_exit, update_with_vault, vault_key};

/// Concrete entry hop ready to pass into a [`crate::BootPlan`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum BootEntry {
    #[default]
    Direct,
    Http(anclav_domain::Proxy),
    Socks5(anclav_domain::Proxy),
    Tor {
        port: u16,
        isolation: Option<String>,
    },
    /// The SSH-server entry's local socket, and the server's own addresses when
    /// known up front (refused to the guest through it, ADR 0035).
    UnixSocks5 {
        socket: PathBuf,
        server: Vec<IpAddr>,
    },
    WireGuard(Box<WireGuard>),
}

impl BootEntry {
    /// The SSH-server entry at `socket`, its server's addresses not needed (an
    /// app's own check through it).
    pub fn ssh_socket(socket: PathBuf) -> Self {
        Self::UnixSocks5 {
            socket,
            server: Vec::new(),
        }
    }

    /// Extracts secrets for `VmSecrets::entry` (never written to `spec.json`).
    pub fn secrets(&self) -> ExitSecrets {
        match self {
            Self::Http(p) | Self::Socks5(p) => ExitSecrets {
                proxy_password: p.auth().map(|c| c.password.clone()),
                ..ExitSecrets::default()
            },
            Self::WireGuard(w) => ExitSecrets {
                wg_private_key: Some(w.private_key.clone()),
                wg_preshared_key: w.preshared_key.clone(),
                ..ExitSecrets::default()
            },
            Self::Direct | Self::Tor { .. } | Self::UnixSocks5 { .. } => ExitSecrets::default(),
        }
    }
}

/// A started SSH-server entry: its local socket, and the addresses `ssh` reached
/// the server at, when they are known here (no route of the server's own).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshEntry {
    pub socket: PathBuf,
    pub server: Vec<IpAddr>,
}

/// Port implemented by `anclav-remote`: the machine's server links (ADR 0034,
/// 0035), processes that live as long as the machine and reach one of the
/// person's servers the way it is kept now. The SSH entry hop's `ssh -N -D`
/// runs in its link; the SSH exit's `ssh` (in the VMM) reaches its link.
pub trait EntryTunnel {
    fn start_ssh_entry(&self, profile: &ProfileId, server: &ServerId) -> PortResult<SshEntry>;
    fn stop_ssh_entry(&self, profile: &ProfileId) -> PortResult<()>;
    /// Starts `profile`'s exit link when its SSH exit goes to a kept server
    /// (named, or found by its address and pinned key: then named here);
    /// true when the exit is to go through it. Without the servers at hand, an
    /// exit that names a kept server is refused rather than dialed directly.
    fn start_exit_link(&self, _profile: &ProfileId, exit: &mut SshExit) -> PortResult<bool> {
        if exit.server.is_some() {
            Err("an SSH exit to a kept server needs the app's servers".into())
        } else {
            Ok(false)
        }
    }
    /// Ends `profile`'s exit link (a start that failed).
    fn stop_exit_link(&self, _profile: &ProfileId) -> PortResult<()> {
        Ok(())
    }
    /// Makes anew the links of running machines that reach `server`, or go
    /// through it: its way changed, so their connections go the new way now.
    fn relink(&self, _server: &ServerId) -> PortResult<()> {
        Ok(())
    }
}

/// Stand-in where the person's servers are not at hand (tests, starts with no
/// SSH exit or entry): it fails closed. An SSH entry or an SSH exit is refused,
/// since nothing here can tell whether its server is one kept with a route.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoEntryTunnel;

impl EntryTunnel for NoEntryTunnel {
    fn start_ssh_entry(&self, _profile: &ProfileId, _server: &ServerId) -> PortResult<SshEntry> {
        Err("SSH server entry is not available in this context".into())
    }

    fn stop_ssh_entry(&self, _profile: &ProfileId) -> PortResult<()> {
        Ok(())
    }

    fn start_exit_link(&self, _profile: &ProfileId, _exit: &mut SshExit) -> PortResult<bool> {
        Err("an SSH exit needs the app's servers to start".into())
    }
}

/// The entry hop `profile`'s machine uses, given the global `default_entry`.
///
/// The global entry hop hides this computer's address from exit providers, so it
/// applies only to machines that run here. A machine on a server already leaves from
/// the server, and its secrets would be handed to that server at every start: there
/// `Inherit` means no entry hop. A server profile gets one only by its own `Custom`
/// entry, whose credentials are that profile's.
pub fn effective_entry_route(profile: &Profile, default_entry: &EntryRoute) -> EntryRoute {
    match &profile.entry {
        EntryOverride::Inherit if profile.location.is_local() => default_entry.clone(),
        EntryOverride::Inherit | EntryOverride::Off => EntryRoute::Off,
        EntryOverride::Custom(route) => route.clone(),
    }
}

/// The entry hop a connection this computer makes for `profile` uses (a check of its
/// exit from here): the global default applies wherever the machine runs.
pub(crate) fn entry_route_from_here(profile: &Profile, default_entry: &EntryRoute) -> EntryRoute {
    match &profile.entry {
        EntryOverride::Inherit => default_entry.clone(),
        EntryOverride::Off => EntryRoute::Off,
        EntryOverride::Custom(route) => route.clone(),
    }
}

/// Reads the profile's own custom entry config (joined with its secrets) if set to `Custom`.
pub fn profile_entry_config(
    profile: &Profile,
    vault: &impl SecretVault,
) -> Result<Option<EntryConfig>, AppError> {
    let EntryOverride::Custom(route) = &profile.entry else {
        return Ok(None);
    };
    let secrets = if route.has_secrets() {
        kept(vault, profile)?.entry
    } else {
        ExitSecrets::default()
    };
    route
        .clone()
        .join(secrets)
        .map(Some)
        .map_err(|source| AppError::Entry {
            id: Some(profile.id.clone()),
            source,
        })
}

/// Reads the global default entry config joined with its secrets from the vault.
pub fn default_entry_config(
    default_entry: &EntryRoute,
    vault: &impl SecretVault,
) -> Result<EntryConfig, AppError> {
    let secrets = if default_entry.has_secrets() {
        vault
            .get(&VaultId::default_entry())
            .step("read the default entry's secrets")?
            .entry
    } else {
        ExitSecrets::default()
    };
    default_entry
        .clone()
        .join(secrets)
        .map_err(|source| AppError::Entry { id: None, source })
}

/// Saves secrets for the global default entry in the vault and returns its public route.
pub fn save_default_entry(config: &EntryConfig, vault: &impl SecretVault) -> Result<EntryRoute, AppError> {
    config
        .validate()
        .map_err(|source| AppError::Entry { id: None, source })?;
    let (route, entry_secrets) = config.split();
    let key = VaultId::default_entry();
    let secrets = ProfileSecrets {
        entry: entry_secrets,
        ..ProfileSecrets::default()
    };
    vault
        .set(&key, &secrets)
        .step("keep the default entry's secrets")?;
    Ok(route)
}

/// Updates a profile's entry override, validating compatibility with its exit and storing
/// any custom entry secrets in the profile's vault item.
pub fn set_profile_entry(
    store: &impl ProfileStore,
    vault: &impl SecretVault,
    proxies: &impl ProxyStore,
    id: &ProfileId,
    choice: ProfileEntryChoice,
) -> Result<Profile, AppError> {
    let (override_val, entry_secrets) = match choice {
        ProfileEntryChoice::Inherit => (EntryOverride::Inherit, ExitSecrets::default()),
        ProfileEntryChoice::Off => (EntryOverride::Off, ExitSecrets::default()),
        ProfileEntryChoice::Custom(cfg) => {
            cfg.validate().map_err(|source| AppError::Entry {
                id: Some(id.clone()),
                source,
            })?;
            let (route, secrets) = cfg.split();
            (EntryOverride::Custom(route), secrets)
        }
    };
    // The vault is put back, under the lock, if the profile is not saved: the old
    // entry must never be paired with the new one's secrets.
    let (profile, ()) = update_with_vault(store, vault, id, |profile, writes| {
        if let EntryOverride::Custom(route) = &override_val {
            if !profile.location.is_local() && matches!(route, EntryRoute::SshServer { .. }) {
                return Err(AppError::Entry {
                    id: Some(id.clone()),
                    source: EntryError::SshEntryOnRemoteProfile,
                });
            }
            let exit = resolve_public_exit(&profile.exit, proxies)?;
            validate_entry_for_exit(route, &exit).map_err(|source| AppError::Entry {
                id: Some(id.clone()),
                source,
            })?;
        }
        let key = vault_key(profile);
        let before = writes.get(&key)?;
        if before.entry != entry_secrets {
            let kept_secrets = ProfileSecrets {
                entry: entry_secrets,
                ..before.clone()
            };
            writes.set(&key, before, &kept_secrets, "keep the entry's secrets")?;
        }
        profile.entry = override_val;
        Ok(())
    })?;
    Ok(profile)
}

/// Input to [`set_profile_entry`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileEntryChoice {
    Inherit,
    Off,
    Custom(EntryConfig),
}

/// Validates compatibility and joins secrets for the entry hop of the profile's machine.
/// Strictly fail-closed: rejects incompatible combinations and SSH entry on remote profiles.
pub fn resolve_entry_config(
    profile: &Profile,
    default_entry: &EntryRoute,
    vault: &impl SecretVault,
    proxies: &impl ProxyStore,
) -> Result<EntryConfig, AppError> {
    join_entry(profile, effective_entry_route(profile, default_entry), vault, proxies)
}

/// As [`resolve_entry_config`], for a connection this computer makes through the
/// profile's exit (an IP check): the global default applies to server profiles too,
/// since the connection leaves from here.
pub fn resolve_entry_config_here(
    profile: &Profile,
    default_entry: &EntryRoute,
    vault: &impl SecretVault,
    proxies: &impl ProxyStore,
) -> Result<EntryConfig, AppError> {
    join_entry(profile, entry_route_from_here(profile, default_entry), vault, proxies)
}

/// Resolves the entry hop for probing a candidate proxy exit from this computer:
/// - uses `entry_route_from_here` (so remote profiles on `Inherit` still route through
///   the global entry hop instead of leaking this computer's address);
/// - never short-circuits on `PublicExit::None` (offline profiles);
/// - validates only the entry route itself, never against the profile's old saved exit
///   (a candidate proxy exit is compatible with every entry hop).
pub(crate) fn resolve_entry_config_for_proxy_probe(
    profile: &Profile,
    default_entry: &EntryRoute,
    vault: &impl SecretVault,
) -> Result<EntryConfig, AppError> {
    let route = entry_route_from_here(profile, default_entry);
    if route.is_off() {
        return Ok(EntryConfig::Off);
    }
    join_entry_secrets(profile, route, vault)
}

fn join_entry(
    profile: &Profile,
    route: EntryRoute,
    vault: &impl SecretVault,
    proxies: &impl ProxyStore,
) -> Result<EntryConfig, AppError> {
    if !profile.location.is_local() && matches!(route, EntryRoute::SshServer { .. }) {
        return Err(AppError::Entry {
            id: Some(profile.id.clone()),
            source: EntryError::SshEntryOnRemoteProfile,
        });
    }
    let exit = resolve_public_exit(&profile.exit, proxies)?;
    validate_entry_for_exit(&route, &exit).map_err(|source| AppError::Entry {
        id: Some(profile.id.clone()),
        source,
    })?;
    if route.is_off() || matches!(exit, PublicExit::None) {
        return Ok(EntryConfig::Off);
    }
    join_entry_secrets(profile, route, vault)
}

fn join_entry_secrets(
    profile: &Profile,
    route: EntryRoute,
    vault: &impl SecretVault,
) -> Result<EntryConfig, AppError> {
    let secrets = if !route.has_secrets() {
        ExitSecrets::default()
    } else if matches!(profile.entry, EntryOverride::Custom(_)) {
        kept(vault, profile)?.entry
    } else {
        vault
            .get(&VaultId::default_entry())
            .step("read the default entry's secrets")?
            .entry
    };
    route.join(secrets).map_err(|source| AppError::Entry {
        id: Some(profile.id.clone()),
        source,
    })
}

/// Resolves and validates the entry hop for a boot, starting the SSH `-D` tunnel if needed.
/// Strictly fail-closed: rejects incompatible combinations rather than bypassing.
pub fn resolve_boot_entry(
    profile: &Profile,
    default_entry: &EntryRoute,
    vault: &impl SecretVault,
    proxies: &impl ProxyStore,
    tunnel: &dyn EntryTunnel,
) -> Result<BootEntry, AppError> {
    match resolve_entry_config(profile, default_entry, vault, proxies)? {
        EntryConfig::Off => Ok(BootEntry::Direct),
        EntryConfig::Http(p) => Ok(BootEntry::Http(p)),
        EntryConfig::Socks5(p) => Ok(BootEntry::Socks5(p)),
        EntryConfig::Tor { port } => Ok(BootEntry::Tor {
            port,
            isolation: Some(profile.id.as_str().to_owned()),
        }),
        EntryConfig::WireGuard(w) => Ok(BootEntry::WireGuard(w)),
        EntryConfig::SshServer(server_id) => {
            let started = tunnel
                .start_ssh_entry(&profile.id, &server_id)
                .step("start the SSH entry tunnel")?;
            Ok(BootEntry::UnixSocks5 {
                socket: started.socket,
                server: started.server,
            })
        }
    }
}

/// Validates compatibility of a profile's effective entry before starting or restarting.
pub fn check_entry_ready(
    profile: &Profile,
    default_entry: &EntryRoute,
    vault: &impl SecretVault,
    proxies: &impl ProxyStore,
) -> Result<(), AppError> {
    let _ = resolve_entry_config(profile, default_entry, vault, proxies)?;
    Ok(())
}

#[cfg(test)]
#[path = "entry_tests.rs"]
mod tests;
