//! An exit taken apart: what may be written to disk (`PublicExit`) and the secrets
//! (`ExitSecrets`: a proxy's password, WireGuard's private and preshared keys),
//! which are kept elsewhere (the macOS Keychain, a process's stdin) and joined back
//! only where the exit is used.

use std::collections::BTreeMap;
use std::fmt;
use std::net::Ipv4Addr;

use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::disk_key::DiskKey;
use crate::endpoint::EndpointName;
use crate::network::{Exit, ExitError};
use crate::profile_vault::VaultEntry;
use crate::provider::{ApiKey, Provider, SecretVar, session_secrets};
use crate::proxy::{Credentials, Proxy, ProxyNames};
use crate::proxy_library::ProxyId;
use crate::ssh_exit::{PublicSshExit, SshExit};
use crate::tor::TorConfig;
use crate::variables::{SecretName, SecretValue};
use crate::wireguard::{Ipv4Net, WgEndpoint, WgKey, WireGuard};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicProxy {
    pub host: String,
    pub port: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    #[serde(default)]
    pub names: ProxyNames,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicWireGuard {
    pub address: Ipv4Net,
    pub dns: Vec<Ipv4Addr>,
    pub mtu: Option<u16>,
    pub peer_public_key: WgKey,
    pub endpoint: WgEndpoint,
    pub allowed_ips: Vec<Ipv4Net>,
    pub keepalive_s: Option<u16>,
    /// Whether a preshared key belongs to it (kept with the secrets).
    #[serde(default)]
    pub preshared: bool,
}

/// An exit without its secrets: safe to write to disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PublicExit {
    None,
    System,
    Http(PublicProxy),
    Socks5(PublicProxy),
    #[serde(rename = "wireguard")]
    WireGuard(Box<PublicWireGuard>),
    /// References a proxy in the shared library (`proxies.json`).
    Saved {
        id: ProxyId,
    },
    /// Embedded Tor client (`arti-client`); DNS and TCP route strictly over Tor.
    Tor(TorConfig),
    /// Managed host-side OpenSSH dynamic SOCKS5 tunnel (ADR 0034).
    Ssh(Box<PublicSshExit>),
}

impl PublicExit {
    /// Whether this exit carries UDP packets (only WireGuard tunnels carry UDP;
    /// TCP-only proxies, the host stack's stream exit, and `None` drop UDP).
    pub const fn supports_udp(&self) -> bool {
        matches!(self, Self::WireGuard(_))
    }
}

/// An exit's secrets; never printed.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExitSecrets {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy_password: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wg_private_key: Option<WgKey>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wg_preshared_key: Option<WgKey>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssh_private_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssh_passphrase: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssh_jump_private_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssh_jump_passphrase: Option<String>,
}

impl fmt::Debug for ExitSecrets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ExitSecrets(***)")
    }
}

impl ExitSecrets {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl Zeroize for ExitSecrets {
    fn zeroize(&mut self) {
        self.proxy_password.zeroize();
        self.wg_private_key.zeroize();
        self.wg_preshared_key.zeroize();
        self.ssh_private_key.zeroize();
        self.ssh_passphrase.zeroize();
        self.ssh_jump_private_key.zeroize();
        self.ssh_jump_passphrase.zeroize();
    }
}

impl Drop for ExitSecrets {
    fn drop(&mut self) {
        self.zeroize();
    }
}

impl ZeroizeOnDrop for ExitSecrets {}

/// Everything secret of a profile, kept as one vault item: its exit's secrets (at
/// the top, as stored before keys existed), its providers' API keys and its own
/// endpoints' (ADR 0016).
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileSecrets {
    #[serde(flatten)]
    pub exit: ExitSecrets,
    #[serde(default, skip_serializing_if = "ExitSecrets::is_empty")]
    pub entry: ExitSecrets,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub providers: BTreeMap<Provider, ApiKey>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub endpoints: BTreeMap<EndpointName, ApiKey>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variables: BTreeMap<SecretName, SecretValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disk_key: Option<DiskKey>,
    /// Per-profile encrypted credentials & TOTP vault entries; host-only, never sent to the guest.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vault: Vec<VaultEntry>,
}

impl fmt::Debug for ProfileSecrets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ProfileSecrets(***)")
    }
}

impl ProfileSecrets {
    pub fn is_empty(&self) -> bool {
        self.exit.is_empty()
            && self.entry.is_empty()
            && self.providers.is_empty()
            && self.endpoints.is_empty()
            && self.variables.is_empty()
            && self.disk_key.is_none()
            && self.vault.is_empty()
    }

    /// The variables of the machine's sessions: the providers' keys, the endpoints',
    /// then the person's own variables.
    pub fn sessions(&self) -> Vec<SecretVar> {
        let mut vars = session_secrets(&self.providers);
        vars.extend(self.endpoints.iter().map(|(name, key)| SecretVar {
            name: name.key_var().as_str().to_owned(),
            value: key.clone().into(),
        }));
        vars.extend(self.variables.iter().map(|(name, value)| SecretVar {
            name: name.as_str().to_owned(),
            value: value.clone(),
        }));
        vars
    }
}

fn public_proxy(p: &Proxy) -> (PublicProxy, Option<String>) {
    let public = PublicProxy {
        host: p.host().to_owned(),
        port: p.port(),
        user: p.auth().map(|c| c.user.clone()),
        names: p.names(),
    };
    (public, p.auth().map(|c| c.password.clone()))
}

impl Exit {
    /// The exit as it may be stored, and its secrets.
    pub fn split(&self) -> (PublicExit, ExitSecrets) {
        let mut secrets = ExitSecrets::default();
        let public = match self {
            Self::None => PublicExit::None,
            Self::System => PublicExit::System,
            Self::Http(p) | Self::Socks5(p) => {
                let (public, password) = public_proxy(p);
                secrets.proxy_password = password;
                if matches!(self, Self::Http(_)) {
                    PublicExit::Http(public)
                } else {
                    PublicExit::Socks5(public)
                }
            }
            Self::WireGuard(w) => {
                secrets.wg_private_key = Some(w.private_key.clone());
                secrets.wg_preshared_key.clone_from(&w.preshared_key);
                PublicExit::WireGuard(Box::new(PublicWireGuard {
                    address: w.address,
                    dns: w.dns.clone(),
                    mtu: w.mtu,
                    peer_public_key: w.peer_public_key.clone(),
                    endpoint: w.endpoint.clone(),
                    allowed_ips: w.allowed_ips.clone(),
                    keepalive_s: w.keepalive_s,
                    preshared: w.preshared_key.is_some(),
                }))
            }
            Self::Tor(cfg) => PublicExit::Tor(cfg.clone()),
            Self::Ssh(s) => {
                secrets.ssh_private_key = Some(s.private_key.clone());
                secrets.ssh_passphrase = s.passphrase.clone().filter(|p| !p.is_empty());
                if let Some(jump) = &s.jump {
                    secrets.ssh_jump_private_key = Some(jump.private_key.clone());
                    secrets.ssh_jump_passphrase = jump.passphrase.as_ref().filter(|p| !p.is_empty()).cloned();
                }
                PublicExit::Ssh(Box::new(s.metadata()))
            }
        };
        (public, secrets)
    }

    /// The part of the exit that may be shown or stored.
    pub fn public(&self) -> PublicExit {
        self.split().0
    }
}

fn join_proxy(p: PublicProxy, password: Option<String>) -> Result<Proxy, ExitError> {
    let auth = match (p.user, password) {
        (None, _) => None,
        (Some(user), Some(password)) => Some(Credentials { user, password }),
        (Some(_), None) => return Err(ExitError::SecretMissing("the proxy's password")),
    };
    Ok(Proxy::new(&p.host, p.port, auth)?.with_names(p.names))
}

impl PublicProxy {
    /// Whether the proxy's own address is the host or a private network.
    pub fn is_local(&self) -> bool {
        crate::proxy::is_local_host(&self.host)
    }
}

impl PublicExit {
    /// Profiles stored before exits existed connected from the host.
    pub fn stored_before_exits() -> Self {
        Self::System
    }

    /// Whether the exit needs secrets to be used.
    pub fn has_secrets(&self) -> bool {
        match self {
            Self::None | Self::System | Self::Saved { .. } | Self::Tor(_) => false,
            Self::Http(p) | Self::Socks5(p) => p.user.is_some(),
            Self::WireGuard(_) | Self::Ssh(_) => true,
        }
    }

    /// The whole exit again; an error names a missing secret, never its value.
    pub fn join(self, mut secrets: ExitSecrets) -> Result<Exit, ExitError> {
        Ok(match self {
            Self::None => Exit::None,
            Self::System => Exit::System,
            Self::Http(p) => Exit::Http(join_proxy(p, secrets.proxy_password.take())?),
            Self::Socks5(p) => Exit::Socks5(join_proxy(p, secrets.proxy_password.take())?),
            Self::WireGuard(w) => {
                let w = *w;
                let private_key = secrets
                    .wg_private_key
                    .take()
                    .ok_or(ExitError::SecretMissing("the tunnel's private key"))?;
                let preshared_key = match (w.preshared, secrets.wg_preshared_key.take()) {
                    (false, _) => None,
                    (true, Some(k)) => Some(k),
                    (true, None) => return Err(ExitError::SecretMissing("the tunnel's preshared key")),
                };
                Exit::WireGuard(Box::new(WireGuard {
                    private_key,
                    address: w.address,
                    dns: w.dns,
                    mtu: w.mtu,
                    peer_public_key: w.peer_public_key,
                    preshared_key,
                    endpoint: w.endpoint,
                    allowed_ips: w.allowed_ips,
                    keepalive_s: w.keepalive_s,
                }))
            }
            Self::Saved { .. } => return Err(ExitError::SavedUnresolved),
            Self::Tor(cfg) => {
                cfg.validate()?;
                Exit::Tor(cfg)
            }
            Self::Ssh(s) => {
                let s = *s;
                let private_key = secrets
                    .ssh_private_key
                    .take()
                    .ok_or(ExitError::SecretMissing("the SSH exit's private key"))?;
                let passphrase = match (s.has_passphrase, secrets.ssh_passphrase.take()) {
                    (false, _) => None,
                    (true, Some(p)) if !p.is_empty() => Some(p),
                    (true, _) => return Err(ExitError::SecretMissing("the SSH exit's passphrase")),
                };
                s.validate()?;
                let mut ssh = SshExit::new(
                    &s.host, s.port, &s.user, &s.host_key, s.names, private_key, passphrase,
                )?
                .at_server(s.server);
                if let Some(jump) = s.jump {
                    let key = secrets
                        .ssh_jump_private_key
                        .take()
                        .ok_or(ExitError::SecretMissing("the SSH jump host's private key"))?;
                    let pass = if jump.has_passphrase {
                        let p = secrets
                            .ssh_jump_passphrase
                            .take()
                            .filter(|p| !p.is_empty())
                            .ok_or(ExitError::SecretMissing("the SSH jump host's passphrase"))?;
                        Some(p)
                    } else {
                        None
                    };
                    ssh.jump = Some(Box::new(crate::SshJumpHost::new(
                        &jump.host, jump.port, &jump.user, &jump.host_key, key, pass,
                    )?));
                }
                Exit::Ssh(Box::new(ssh))
            }
        })
    }

    /// The MTU the guest gets with this exit.
    pub fn guest_mtu(&self) -> u16 {
        match self {
            Self::WireGuard(w) => w.mtu.unwrap_or(crate::wireguard::DEFAULT_TUNNEL_MTU),
            _ => crate::addressing::ETHERNET_MTU,
        }
    }
}

/// Shows the exit as `anclav show` does: never a secret.
impl fmt::Display for PublicExit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let proxy = |f: &mut fmt::Formatter<'_>, scheme: &str, p: &PublicProxy| {
            write!(f, "{scheme}://")?;
            if let Some(u) = &p.user {
                write!(f, "{u}:***@")?;
            }
            if p.host.contains(':') {
                write!(f, "[{}]:{}", p.host, p.port)
            } else {
                write!(f, "{}:{}", p.host, p.port)
            }
        };
        match self {
            Self::None => f.write_str("none"),
            Self::System => f.write_str("system"),
            Self::Http(p) => proxy(f, "http", p),
            Self::Socks5(p) => proxy(f, "socks5", p),
            Self::WireGuard(w) => write!(
                f,
                "wireguard {} (address {}, peer {})",
                w.endpoint, w.address.addr, w.peer_public_key
            ),
            Self::Saved { id } => write!(f, "saved:{id}"),
            Self::Tor(cfg) if cfg.bridges.is_empty() => f.write_str("tor"),
            Self::Tor(cfg) => {
                let n = cfg.bridges.len();
                let noun = if n == 1 { "bridge" } else { "bridges" };
                write!(f, "tor ({n} {noun})")
            }
            Self::Ssh(s) => f.write_str(&s.endpoint_label()),
        }
    }
}

#[cfg(test)]
#[path = "secrets_tests.rs"]
mod tests;
