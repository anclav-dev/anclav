//! BYOK API key management (stored encrypted in `vault.enc` under
//! [`VaultId::ip_reputation`]) and fail-closed exit route resolution for
//! on-demand IP quality checks.

use std::fmt;
use std::path::Path;

use anclav_domain::{
    EntryConfig, EntryRoute, Exit, ProfileId, ProxyId, SecretName, SecretValue, VaultId,
};
use zeroize::Zeroizing;

use crate::check_entry::{CheckRoute, check_entry};
use crate::entry::{BootEntry, resolve_entry_config_here};
use crate::error::{AppError, StepExt};
use crate::ports::{ProfileStore, ProxyStore, ProxyVault, SecretVault};
use crate::stored::{load, resolve_exit};

const MAX_KEY_LEN: usize = 256;

/// Supported BYOK third-party IP reputation providers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpReputationProvider {
    Ipqs,
    IpData,
    AbuseIpDb,
}

impl IpReputationProvider {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ipqs" => Some(Self::Ipqs),
            "ipdata" => Some(Self::IpData),
            "abuseipdb" => Some(Self::AbuseIpDb),
            _ => None,
        }
    }

    fn var_name(self) -> &'static str {
        match self {
            Self::Ipqs => "IPQS_API_KEY",
            Self::IpData => "IPDATA_API_KEY",
            Self::AbuseIpDb => "ABUSEIPDB_API_KEY",
        }
    }
}

/// Decrypted BYOK keys kept only in memory during an active check (zeroized on drop).
#[derive(Clone, Default, PartialEq, Eq)]
pub struct IpReputationKeys {
    pub ipqs: Option<Zeroizing<String>>,
    pub ipdata: Option<Zeroizing<String>>,
    pub abuseipdb: Option<Zeroizing<String>>,
}

impl fmt::Debug for IpReputationKeys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IpReputationKeys")
            .field("ipqs", &self.ipqs.as_ref().map(|_| "***"))
            .field("ipdata", &self.ipdata.as_ref().map(|_| "***"))
            .field("abuseipdb", &self.abuseipdb.as_ref().map(|_| "***"))
            .finish()
    }
}

/// Safe boolean presence summary returned to the UI (never exposes key values).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IpReputationKeysStatus {
    pub ipqs: bool,
    pub ipdata: bool,
    pub abuseipdb: bool,
}

impl IpReputationKeys {
    pub const fn status(&self) -> IpReputationKeysStatus {
        IpReputationKeysStatus {
            ipqs: self.ipqs.is_some(),
            ipdata: self.ipdata.is_some(),
            abuseipdb: self.abuseipdb.is_some(),
        }
    }
}

fn secret_name(provider: IpReputationProvider) -> Result<SecretName, AppError> {
    SecretName::try_from(provider.var_name().to_owned()).map_err(|_| {
        AppError::at(
            "build reputation key name",
            "invalid reserved variable name".into(),
        )
    })
}

/// Reads all configured BYOK IP reputation API keys from the encrypted vault.
pub fn load_reputation_keys(vault: &impl SecretVault) -> Result<IpReputationKeys, AppError> {
    let secrets = vault
        .get(&VaultId::ip_reputation())
        .step("read IP quality API keys")?;
    let get = |p: IpReputationProvider| -> Result<Option<Zeroizing<String>>, AppError> {
        let name = secret_name(p)?;
        Ok(secrets
            .variables
            .get(&name)
            .map(|v| Zeroizing::new(v.expose().to_owned())))
    };
    Ok(IpReputationKeys {
        ipqs: get(IpReputationProvider::Ipqs)?,
        ipdata: get(IpReputationProvider::IpData)?,
        abuseipdb: get(IpReputationProvider::AbuseIpDb)?,
    })
}

/// Returns which BYOK IP reputation keys are configured without returning values.
pub fn reputation_keys_status(vault: &impl SecretVault) -> Result<IpReputationKeysStatus, AppError> {
    Ok(load_reputation_keys(vault)?.status())
}

/// Saves or clears one BYOK IP reputation API key inside the encrypted vault.
pub fn set_reputation_key(
    vault: &impl SecretVault,
    provider: IpReputationProvider,
    raw_key: Option<&str>,
) -> Result<IpReputationKeysStatus, AppError> {
    let key_id = VaultId::ip_reputation();
    let var = secret_name(provider)?;
    let mut secrets = vault.get(&key_id).step("read IP quality API keys")?;
    match raw_key.map(str::trim).filter(|s| !s.is_empty()) {
        None => {
            secrets.variables.remove(&var);
        }
        Some(value) => {
            if value.len() > MAX_KEY_LEN
                || value
                    .bytes()
                    .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
            {
                return Err(AppError::at(
                    "validate IP quality API key",
                    "API key must be printable non-whitespace characters (up to 256 chars)".into(),
                ));
            }
            let secret_val = SecretValue::try_from(value.to_owned()).map_err(|_| {
                AppError::at(
                    "validate IP quality API key",
                    "API key contains invalid characters".into(),
                )
            })?;
            secrets.variables.insert(var, secret_val);
        }
    }
    vault.set(&key_id, &secrets).step("save IP quality API keys")?;
    reputation_keys_status(vault)
}

/// Resolves a profile's fail-closed `(BootEntry, Exit)` route for an on-demand
/// IP quality check without starting any VM.
pub fn resolve_profile_ip_quality_route(
    id: &ProfileId,
    default_entry: &EntryRoute,
    ssh_socket: Option<&Path>,
    servers: &dyn crate::ServerStore,
    profiles: &impl ProfileStore,
    proxies: &impl ProxyStore,
    vault: &(impl SecretVault + ProxyVault),
) -> Result<(BootEntry, Exit), AppError> {
    let profile = load(profiles, id)?;
    if !profile.location.is_local() {
        return Err(AppError::OnServer(id.clone()));
    }
    if crate::ssh_exit_link::requires_server_route(&profile.exit, servers)? {
        return Err(AppError::at(
            "resolve IP quality route",
            "SSH exit or jump host requires a kept server route and cannot be checked directly".into(),
        ));
    }
    let exit = resolve_exit(&profile, vault, proxies)?;
    let entry = match resolve_entry_config_here(&profile, default_entry, vault, proxies)? {
        EntryConfig::Off => BootEntry::Direct,
        EntryConfig::Http(p) => BootEntry::Http(p),
        EntryConfig::Socks5(p) => BootEntry::Socks5(p),
        EntryConfig::Tor { port } => BootEntry::Tor {
            port,
            isolation: Some(profile.id.as_str().to_owned()),
        },
        EntryConfig::WireGuard(w) => BootEntry::WireGuard(w),
        EntryConfig::SshServer(_) => match ssh_socket {
            Some(sock) => BootEntry::ssh_socket(sock.to_owned()),
            None => {
                return Err(AppError::at(
                    "resolve SSH entry hop",
                    "SSH entry tunnel is not running; start the profile first".into(),
                ));
            }
        },
    };
    Ok((entry, exit))
}

/// Resolves a saved proxy's [`Exit`] (including encrypted password from `ProxyVault`)
/// and the entry hop its check goes through (`route`, ADR 0029): a profile using
/// it that has an entry hop lends it; never straight from this computer while an
/// entry hop is on.
pub fn resolve_saved_proxy_ip_quality_route(
    proxy_id: &ProxyId,
    route: &CheckRoute,
    profiles: &impl ProfileStore,
    proxies: &impl ProxyStore,
    vault: &(impl SecretVault + ProxyVault),
) -> Result<(BootEntry, Exit), AppError> {
    let exit = {
        let _lock = proxies.lock().step("lock saved proxies")?;
        let saved = proxies
            .load(proxy_id)
            .step("load saved proxy")?
            .ok_or_else(|| AppError::ProxyNotFound(proxy_id.clone()))?;
        let secrets = crate::stored::saved_secrets(&saved, vault, proxies)?;
        saved
            .join(secrets.password)
            .map_err(|source| AppError::ProxyExit {
                id: proxy_id.clone(),
                source,
            })?
    };
    let route = route.for_saved(proxy_id, profiles)?;
    Ok((check_entry(&route, profiles, vault)?, exit))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::FakeVault;

    #[test]
    fn stores_updates_clears_and_redacts_reputation_api_keys_in_vault() {
        let vault = FakeVault::default();
        assert_eq!(
            reputation_keys_status(&vault).unwrap(),
            IpReputationKeysStatus::default()
        );

        let st = set_reputation_key(&vault, IpReputationProvider::Ipqs, Some("key-ipqs-123")).unwrap();
        assert!(st.ipqs && !st.ipdata && !st.abuseipdb);

        let st = set_reputation_key(&vault, IpReputationProvider::AbuseIpDb, Some("key-abuse-456")).unwrap();
        assert!(st.ipqs && !st.ipdata && st.abuseipdb);

        let loaded = load_reputation_keys(&vault).unwrap();
        assert_eq!(loaded.ipqs.as_deref().map(String::as_str), Some("key-ipqs-123"));
        assert_eq!(
            loaded.abuseipdb.as_deref().map(String::as_str),
            Some("key-abuse-456")
        );
        let dbg = format!("{loaded:?}");
        assert!(!dbg.contains("key-ipqs-123"));
        assert!(!dbg.contains("key-abuse-456"));

        // Whitespace / control characters are rejected.
        assert!(set_reputation_key(&vault, IpReputationProvider::IpData, Some("bad key\n")).is_err());

        // Clearing removes the key from vault.
        let st = set_reputation_key(&vault, IpReputationProvider::Ipqs, None).unwrap();
        assert!(!st.ipqs && st.abuseipdb);
        let st = set_reputation_key(&vault, IpReputationProvider::AbuseIpDb, Some("   ")).unwrap();
        assert_eq!(st, IpReputationKeysStatus::default());
        assert!(
            SecretVault::get(&vault, &VaultId::ip_reputation())
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn resolve_profile_ip_quality_route_refuses_remote_and_kept_server_ssh_exits() {
        use anclav_domain::{Location, ProxyNames, PublicSshExit, ServerId};
        use rand::SeedableRng;
        use rand::rngs::StdRng;

        use crate::fakes::{FakeHost, FakeStore};
        use crate::ports::ProfileStore as _;
        use crate::profiles::ProfileService;

        let store = FakeStore::default();
        let vault = FakeVault::default();
        let svc = ProfileService::new(&store, &FakeHost, &vault);
        let sid = ServerId::try_from("0123456789abcdef").unwrap();

        let mut remote = svc.create("Remote", &mut StdRng::seed_from_u64(1)).unwrap();
        remote.location = Location::Server(sid.clone());
        store.save(&remote).unwrap();
        let err = resolve_profile_ip_quality_route(
            &remote.id,
            &EntryRoute::Off,
            None,
            &crate::fakes::FakeServers::default(),
            &store,
            &crate::NoProxies,
            &vault,
        )
        .unwrap_err();
        assert!(
            matches!(err, AppError::OnServer(ref got) if *got == remote.id),
            "{err:?}"
        );

        let mut local_ssh = svc.create("ServerSsh", &mut StdRng::seed_from_u64(2)).unwrap();
        local_ssh.exit = anclav_domain::PublicExit::Ssh(Box::new(PublicSshExit {
            host: "198.51.100.10".into(),
            port: 22,
            user: "tunnel".into(),
            host_key: "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl"
                .into(),
            names: ProxyNames::Proxy,
            has_passphrase: false,
            jump: None,
            server: Some(sid),
        }));
        store.save(&local_ssh).unwrap();
        let err = resolve_profile_ip_quality_route(
            &local_ssh.id,
            &EntryRoute::Off,
            None,
            &crate::fakes::FakeServers::default(),
            &store,
            &crate::NoProxies,
            &vault,
        )
        .unwrap_err();
        assert!(err.to_string().contains("kept server"), "{err}");
    }
}
