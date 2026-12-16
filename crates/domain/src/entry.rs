//! Entry hops: an optional fail-closed first hop (`Entry -> Exit`) hiding this
//! computer's real IP from the profile's exit proxy provider (ADR 0029).
//!
//! Public configuration (`EntryRoute`, `EntryOverride`) is safe to store in
//! `settings.json` and `profile.json`; proxy passwords and WireGuard keys live
//! in the secret store (`ExitSecrets`) and are joined only when needed.

use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::network::ExitError;
use crate::proxy::{Credentials, Proxy, ProxyNames};
use crate::proxy_line::ProxyKind;
use crate::secrets::{ExitSecrets, PublicExit, PublicProxy, PublicWireGuard};
use crate::server::ServerId;
use crate::wireguard::WireGuard;

/// Standard local Tor SOCKS5 port.
pub const DEFAULT_TOR_PORT: u16 = 9050;

const fn default_tor_port() -> u16 {
    DEFAULT_TOR_PORT
}

const fn default_proxy_scheme() -> ProxyKind {
    ProxyKind::Socks5
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum EntryError {
    #[error(transparent)]
    Exit(#[from] ExitError),
    #[error("Tor port must be 1–65535")]
    TorPort,
    #[error("a TCP entry hop cannot carry a WireGuard exit")]
    IncompatibleWithWireGuardExit,
    #[error("WireGuard-over-WireGuard entry chaining is not supported")]
    WireGuardOverWireGuardUnsupported,
    #[error("an entry hop cannot be combined with a Tor exit; use Tor bridges instead")]
    IncompatibleWithTorExit,
    #[error("an entry hop cannot be combined with an SSH exit")]
    IncompatibleWithSshExit,
    #[error("SSH server entry is only supported for local profiles")]
    SshEntryOnRemoteProfile,
    #[error("{0} is not in the secret store")]
    SecretMissing(&'static str),
}

/// Public description of an entry hop (no secrets): safe to store on disk.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EntryRoute {
    /// Disabled (default): connect straight to the exit proxy.
    #[default]
    Off,
    /// HTTP or SOCKS5 entry proxy.
    Proxy {
        #[serde(default = "default_proxy_scheme")]
        scheme: ProxyKind,
        #[serde(flatten)]
        proxy: PublicProxy,
    },
    /// Local Tor SOCKS5 daemon (`127.0.0.1:<port>`) with per-profile stream isolation.
    Tor {
        #[serde(default = "default_tor_port")]
        port: u16,
    },
    /// Userspace WireGuard entry tunnel.
    #[serde(rename = "wireguard")]
    WireGuard(Box<PublicWireGuard>),
    /// SSH server entry (`ssh -N -D <unix-socket>`).
    SshServer { server_id: ServerId },
}

/// Per-profile entry hop setting (defaults to inheriting the global default).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", content = "route", rename_all = "snake_case")]
pub enum EntryOverride {
    /// Use `default_entry` from app settings (which itself defaults to `Off`).
    #[default]
    Inherit,
    /// Explicitly disable the entry hop for this profile even if a global default is set.
    Off,
    /// Use a profile-specific entry hop.
    Custom(EntryRoute),
}

impl EntryOverride {
    pub const fn is_inherit(&self) -> bool {
        matches!(self, Self::Inherit)
    }

    pub fn has_secrets(&self) -> bool {
        match self {
            Self::Custom(route) => route.has_secrets(),
            Self::Inherit | Self::Off => false,
        }
    }
}

/// Complete entry hop with its secrets joined, ready for a boot plan.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum EntryConfig {
    #[default]
    Off,
    Http(Proxy),
    Socks5(Proxy),
    Tor {
        port: u16,
    },
    WireGuard(Box<WireGuard>),
    SshServer(ServerId),
}

impl EntryConfig {
    /// Splits into what may be stored on disk and the secrets for the vault.
    pub fn split(&self) -> (EntryRoute, ExitSecrets) {
        let mut secrets = ExitSecrets::default();
        let route = match self {
            Self::Off => EntryRoute::Off,
            Self::Http(p) | Self::Socks5(p) => {
                let public = PublicProxy {
                    host: p.host().to_owned(),
                    port: p.port(),
                    user: p.auth().map(|c| c.user.clone()),
                    // Entry hops always let the entry proxy resolve the exit proxy's name.
                    names: ProxyNames::Proxy,
                };
                secrets.proxy_password = p.auth().map(|c| c.password.clone());
                let scheme = if matches!(self, Self::Http(_)) {
                    ProxyKind::Http
                } else {
                    ProxyKind::Socks5
                };
                EntryRoute::Proxy {
                    scheme,
                    proxy: public,
                }
            }
            Self::Tor { port } => EntryRoute::Tor { port: *port },
            Self::WireGuard(w) => {
                secrets.wg_private_key = Some(w.private_key.clone());
                secrets.wg_preshared_key.clone_from(&w.preshared_key);
                EntryRoute::WireGuard(Box::new(PublicWireGuard {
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
            Self::SshServer(server_id) => EntryRoute::SshServer {
                server_id: server_id.clone(),
            },
        };
        (route, secrets)
    }

    pub fn validate(&self) -> Result<(), EntryError> {
        if let Self::Tor { port } = self
            && *port == 0
        {
            return Err(EntryError::TorPort);
        }
        Ok(())
    }
}

impl EntryRoute {
    pub const fn is_off(&self) -> bool {
        matches!(self, Self::Off)
    }

    pub fn has_secrets(&self) -> bool {
        match self {
            Self::Off | Self::Tor { .. } | Self::SshServer { .. } => false,
            Self::Proxy { proxy, .. } => proxy.user.is_some(),
            Self::WireGuard(_) => true,
        }
    }

    /// Rejoins the stored public route with its secrets from the vault.
    pub fn join(self, secrets: ExitSecrets) -> Result<EntryConfig, EntryError> {
        match self {
            Self::Off => Ok(EntryConfig::Off),
            Self::Tor { port } => {
                if port == 0 {
                    return Err(EntryError::TorPort);
                }
                Ok(EntryConfig::Tor { port })
            }
            Self::SshServer { server_id } => Ok(EntryConfig::SshServer(server_id)),
            Self::Proxy { scheme, proxy } => {
                let auth = match (proxy.user, secrets.proxy_password) {
                    (None, _) => None,
                    (Some(user), Some(password)) => Some(Credentials { user, password }),
                    (Some(_), None) => return Err(EntryError::SecretMissing("the entry proxy's password")),
                };
                let p = Proxy::new(&proxy.host, proxy.port, auth)?.with_names(ProxyNames::Proxy);
                Ok(match scheme {
                    ProxyKind::Http => EntryConfig::Http(p),
                    ProxyKind::Socks5 => EntryConfig::Socks5(p),
                })
            }
            Self::WireGuard(w) => {
                let w = *w;
                let private_key = secrets
                    .wg_private_key
                    .ok_or(EntryError::SecretMissing("the entry tunnel's private key"))?;
                let preshared_key = match (w.preshared, secrets.wg_preshared_key) {
                    (false, _) => None,
                    (true, Some(k)) => Some(k),
                    (true, None) => {
                        return Err(EntryError::SecretMissing("the entry tunnel's preshared key"));
                    }
                };
                Ok(EntryConfig::WireGuard(Box::new(WireGuard {
                    private_key,
                    address: w.address,
                    dns: w.dns,
                    mtu: w.mtu,
                    peer_public_key: w.peer_public_key,
                    preshared_key,
                    endpoint: w.endpoint,
                    allowed_ips: w.allowed_ips,
                    keepalive_s: w.keepalive_s,
                })))
            }
        }
    }
}

/// Validates that `entry` can fail-closed carry `exit`.
/// Never silently bypasses incompatible combinations.
pub fn validate_entry_for_exit(entry: &EntryRoute, exit: &PublicExit) -> Result<(), EntryError> {
    if let EntryRoute::Tor { port: 0 } = entry {
        return Err(EntryError::TorPort);
    }
    match (entry, exit) {
        (EntryRoute::WireGuard(_), PublicExit::WireGuard(_)) => {
            Err(EntryError::WireGuardOverWireGuardUnsupported)
        }
        (
            EntryRoute::Proxy { .. } | EntryRoute::Tor { .. } | EntryRoute::SshServer { .. },
            PublicExit::WireGuard(_),
        ) => Err(EntryError::IncompatibleWithWireGuardExit),
        (
            EntryRoute::Proxy { .. }
            | EntryRoute::Tor { .. }
            | EntryRoute::WireGuard(_)
            | EntryRoute::SshServer { .. },
            PublicExit::Tor(_),
        ) => Err(EntryError::IncompatibleWithTorExit),
        (
            EntryRoute::Proxy { .. }
            | EntryRoute::Tor { .. }
            | EntryRoute::WireGuard(_)
            | EntryRoute::SshServer { .. },
            PublicExit::Ssh(_),
        ) => Err(EntryError::IncompatibleWithSshExit),
        _ => Ok(()),
    }
}

impl fmt::Display for EntryRoute {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Off => f.write_str("off"),
            Self::Proxy { scheme, proxy } => {
                let s = match scheme {
                    ProxyKind::Http => "http",
                    ProxyKind::Socks5 => "socks5",
                };
                write!(f, "{s}://")?;
                if let Some(u) = &proxy.user {
                    write!(f, "{u}:***@")?;
                }
                if proxy.host.contains(':') {
                    write!(f, "[{}]:{}", proxy.host, proxy.port)
                } else {
                    write!(f, "{}:{}", proxy.host, proxy.port)
                }
            }
            Self::Tor { port } => write!(f, "tor (127.0.0.1:{port})"),
            Self::WireGuard(w) => write!(f, "wireguard {}", w.endpoint),
            Self::SshServer { server_id } => write!(f, "ssh server {server_id}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRIVATE: &str = "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=";
    const PUBLIC: &str = "xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=";

    fn wg() -> WireGuard {
        let conf = format!(
            "[Interface]\nPrivateKey = {PRIVATE}\nAddress = 10.66.0.2/32\n[Peer]\nPublicKey = {PUBLIC}\n\
             Endpoint = vpn.example.com:51820\nAllowedIPs = 0.0.0.0/0\n"
        );
        WireGuard::from_conf(&conf).unwrap()
    }

    #[test]
    fn entry_splits_round_trips_and_never_serializes_secrets() {
        let proxy = EntryConfig::Socks5(
            Proxy::new(
                "entry.example",
                1080,
                Some(Credentials {
                    user: "u".into(),
                    password: "top-secret-password".into(),
                }),
            )
            .unwrap(),
        );
        let tor = EntryConfig::Tor { port: 9050 };
        let wg_entry = EntryConfig::WireGuard(Box::new(wg()));
        let ssh = EntryConfig::SshServer(ServerId::try_from("0123456789abcdef").unwrap());
        for cfg in [EntryConfig::Off, proxy, tor, wg_entry, ssh] {
            let (route, secrets) = cfg.split();
            let json = serde_json::to_string(&route).unwrap();
            assert!(!json.contains("top-secret-password"), "{json}");
            assert!(!json.contains(PRIVATE), "{json}");
            let back: EntryRoute = serde_json::from_str(&json).unwrap();
            assert_eq!(back.join(secrets).unwrap(), cfg);
        }
    }

    #[test]
    fn incompatible_entry_and_exit_combinations_are_rejected() {
        let wg_exit =
            PublicExit::WireGuard(Box::new(match crate::Exit::WireGuard(Box::new(wg())).public() {
                PublicExit::WireGuard(w) => *w,
                _ => unreachable!(),
            }));
        let http_exit = PublicExit::Http(PublicProxy {
            host: "exit.example".into(),
            port: 8080,
            user: None,
            names: ProxyNames::Proxy,
        });
        let tor = EntryRoute::Tor { port: 9050 };
        let wg_entry = EntryConfig::WireGuard(Box::new(wg())).split().0;
        let ssh_entry = EntryRoute::SshServer {
            server_id: ServerId::try_from("0123456789abcdef").unwrap(),
        };

        // Compatible combos
        assert_eq!(validate_entry_for_exit(&EntryRoute::Off, &wg_exit), Ok(()));
        assert_eq!(validate_entry_for_exit(&tor, &http_exit), Ok(()));
        assert_eq!(validate_entry_for_exit(&wg_entry, &http_exit), Ok(()));
        assert_eq!(validate_entry_for_exit(&ssh_entry, &http_exit), Ok(()));

        // Incompatible combos (strictly rejected, never bypassed)
        assert_eq!(
            validate_entry_for_exit(&tor, &wg_exit),
            Err(EntryError::IncompatibleWithWireGuardExit)
        );
        assert_eq!(
            validate_entry_for_exit(&ssh_entry, &wg_exit),
            Err(EntryError::IncompatibleWithWireGuardExit)
        );
        assert_eq!(
            validate_entry_for_exit(&wg_entry, &wg_exit),
            Err(EntryError::WireGuardOverWireGuardUnsupported)
        );
        assert_eq!(
            validate_entry_for_exit(&EntryRoute::Tor { port: 0 }, &http_exit),
            Err(EntryError::TorPort)
        );
    }

    #[test]
    fn entry_override_defaults_to_inherit_and_round_trips() {
        let ov = EntryOverride::default();
        assert!(ov.is_inherit());
        let custom = EntryOverride::Custom(EntryRoute::Tor { port: 9150 });
        let json = serde_json::to_string(&custom).unwrap();
        assert_eq!(serde_json::from_str::<EntryOverride>(&json).unwrap(), custom);
        assert_eq!(
            serde_json::from_str::<EntryOverride>(r#"{"mode":"off"}"#).unwrap(),
            EntryOverride::Off
        );
    }
}
