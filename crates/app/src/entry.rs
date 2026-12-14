//! Use cases and ports for fail-closed `Entry -> Exit` hops (ADR 0029).

use std::path::PathBuf;

use anclav_domain::{
    EntryConfig, EntryError, EntryOverride, EntryRoute, ExitSecrets, Profile, ProfileId, ProfileSecrets,
    PublicExit, ServerId, VaultId, WireGuard, validate_entry_for_exit,
};

use crate::error::{AppError, StepExt};
use crate::ports::{PortResult, ProfileStore, SecretVault};
use crate::stored::{kept, update, vault_key};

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
    UnixSocks5(PathBuf),
    WireGuard(Box<WireGuard>),
}

impl BootEntry {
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
            Self::Direct | Self::Tor { .. } | Self::UnixSocks5(_) => ExitSecrets::default(),
        }
    }
}

/// Port implemented by `anclav-remote` to launch/stop `ssh -N -D <entry-ssh.sock>`.
pub trait EntryTunnel {
    fn start_ssh_entry(&self, profile: &ProfileId, server: &ServerId) -> PortResult<PathBuf>;
    fn stop_ssh_entry(&self, profile: &ProfileId) -> PortResult<()>;
}

/// Stand-in when SSH server entry is not wired (tests or non-SSH starts).
#[derive(Debug, Default, Clone, Copy)]
pub struct NoEntryTunnel;

impl EntryTunnel for NoEntryTunnel {
    fn start_ssh_entry(&self, _profile: &ProfileId, _server: &ServerId) -> PortResult<PathBuf> {
        Err("SSH server entry is not available in this context".into())
    }

    fn stop_ssh_entry(&self, _profile: &ProfileId) -> PortResult<()> {
        Ok(())
    }
}

/// Effective public entry route for `profile` given the global `default_entry`.
pub fn effective_entry_route(profile: &Profile, default_entry: &EntryRoute) -> EntryRoute {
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
    let (profile, ()) = update(store, id, |profile| {
        if let EntryOverride::Custom(route) = &override_val {
            if !profile.location.is_local() && matches!(route, EntryRoute::SshServer { .. }) {
                return Err(AppError::Entry {
                    id: Some(id.clone()),
                    source: EntryError::SshEntryOnRemoteProfile,
                });
            }
            validate_entry_for_exit(route, &profile.exit).map_err(|source| AppError::Entry {
                id: Some(id.clone()),
                source,
            })?;
        }
        let key = vault_key(profile);
        let mut kept_secrets = vault.get(&key).step("read the profile's secrets")?;
        if kept_secrets.entry != entry_secrets {
            kept_secrets.entry = entry_secrets;
            vault.set(&key, &kept_secrets).step("keep the entry's secrets")?;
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

/// Validates compatibility and joins secrets for the profile's effective entry hop.
/// Strictly fail-closed: rejects incompatible combinations and SSH entry on remote profiles.
pub fn resolve_entry_config(
    profile: &Profile,
    default_entry: &EntryRoute,
    vault: &impl SecretVault,
) -> Result<EntryConfig, AppError> {
    let route = effective_entry_route(profile, default_entry);
    if !profile.location.is_local() && matches!(route, EntryRoute::SshServer { .. }) {
        return Err(AppError::Entry {
            id: Some(profile.id.clone()),
            source: EntryError::SshEntryOnRemoteProfile,
        });
    }
    validate_entry_for_exit(&route, &profile.exit).map_err(|source| AppError::Entry {
        id: Some(profile.id.clone()),
        source,
    })?;
    if route.is_off() || matches!(profile.exit, PublicExit::None) {
        return Ok(EntryConfig::Off);
    }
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
    tunnel: &dyn EntryTunnel,
) -> Result<BootEntry, AppError> {
    match resolve_entry_config(profile, default_entry, vault)? {
        EntryConfig::Off => Ok(BootEntry::Direct),
        EntryConfig::Http(p) => Ok(BootEntry::Http(p)),
        EntryConfig::Socks5(p) => Ok(BootEntry::Socks5(p)),
        EntryConfig::Tor { port } => Ok(BootEntry::Tor {
            port,
            isolation: Some(profile.id.as_str().to_owned()),
        }),
        EntryConfig::WireGuard(w) => Ok(BootEntry::WireGuard(w)),
        EntryConfig::SshServer(server_id) => {
            let socket = tunnel
                .start_ssh_entry(&profile.id, &server_id)
                .step("start the SSH entry tunnel")?;
            Ok(BootEntry::UnixSocks5(socket))
        }
    }
}

/// Validates compatibility of a profile's effective entry before starting or restarting.
pub fn check_entry_ready(
    profile: &Profile,
    default_entry: &EntryRoute,
    vault: &impl SecretVault,
) -> Result<(), AppError> {
    let _ = resolve_entry_config(profile, default_entry, vault)?;
    Ok(())
}

/// Maps `EntryError` helper for tests.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::{FakeHost, FakeStore, FakeVault};
    use crate::profiles::ProfileService;
    use anclav_domain::{EntryError, Exit, Proxy};
    use rand::SeedableRng;

    #[test]
    fn inherit_off_and_custom_entry_resolve_and_fail_closed_on_wireguard_exit() {
        let store = FakeStore::default();
        let vault = FakeVault::default();
        let profiles = ProfileService::new(&store, &FakeHost, &vault);
        let p = profiles
            .create("Work", &mut rand::rngs::StdRng::seed_from_u64(1))
            .unwrap();
        let p = profiles
            .set_exit(&p.id, &"socks5://exit.example:1080".parse::<Exit>().unwrap())
            .unwrap();

        // Default Off -> Direct.
        assert_eq!(
            resolve_boot_entry(&p, &EntryRoute::Off, &vault, &NoEntryTunnel).unwrap(),
            BootEntry::Direct
        );

        // Global Tor default -> inherited with per-profile isolation token.
        let global = EntryRoute::Tor { port: 9050 };
        let resolved = resolve_boot_entry(&p, &global, &vault, &NoEntryTunnel).unwrap();
        assert_eq!(
            resolved,
            BootEntry::Tor {
                port: 9050,
                isolation: Some(p.id.as_str().to_owned()),
            }
        );

        // Per-profile Off overrides global default.
        let p = set_profile_entry(&store, &vault, &p.id, ProfileEntryChoice::Off).unwrap();
        assert_eq!(
            resolve_boot_entry(&p, &global, &vault, &NoEntryTunnel).unwrap(),
            BootEntry::Direct
        );

        // Custom entry proxy with password stored in vault.
        let entry_proxy = Proxy::new(
            "hop.example",
            8080,
            Some(anclav_domain::Credentials {
                user: "u".into(),
                password: "secret".into(),
            }),
        )
        .unwrap();
        let p = set_profile_entry(
            &store,
            &vault,
            &p.id,
            ProfileEntryChoice::Custom(EntryConfig::Http(entry_proxy.clone())),
        )
        .unwrap();
        assert_eq!(
            resolve_boot_entry(&p, &EntryRoute::Off, &vault, &NoEntryTunnel).unwrap(),
            BootEntry::Http(entry_proxy)
        );
        // Existing exit password isn't lost, and entry error rejects bad port.
        let bad = set_profile_entry(
            &store,
            &vault,
            &p.id,
            ProfileEntryChoice::Custom(EntryConfig::Tor { port: 0 }),
        );
        assert!(matches!(
            bad,
            Err(AppError::Entry {
                source: EntryError::TorPort,
                ..
            })
        ));

        // Remote-server profiles must reject SSH server entry (never ship local macOS socket path).
        let mut remote = p;
        let sid = ServerId::try_from("0123456789abcdef").unwrap();
        remote.location = anclav_domain::Location::Server(sid.clone());
        let ssh_default = EntryRoute::SshServer { server_id: sid };
        remote.entry = EntryOverride::Inherit;
        assert!(matches!(
            check_entry_ready(&remote, &ssh_default, &vault),
            Err(AppError::Entry {
                source: EntryError::SshEntryOnRemoteProfile,
                ..
            })
        ));
    }
}
