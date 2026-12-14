//! Shared proxy library types: a validated random id (`ProxyId`), a
//! deduplication key (`ProxyKey`), saved proxy metadata (`SavedProxy`), its
//! last check (`ProxyCheck`), and its secret password (`ProxySecrets`).

use std::fmt;
use std::net::IpAddr;

use rand::Rng;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::network::{Exit, ExitError};
use crate::proxy::{Credentials, Proxy};
use crate::proxy_line::ProxyKind;
use crate::secrets::{PublicExit, PublicProxy};

/// Number of lowercase hex characters in a [`ProxyId`].
pub const PROXY_ID_LEN: usize = 12;

/// Maximum length of a user-assigned proxy name.
pub const PROXY_NAME_MAX: usize = 40;

/// Why a proxy library identifier or name is invalid.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ProxyLibraryError {
    #[error("a proxy id is 12 lowercase hex digits")]
    Id,
    #[error("a proxy name must be 1–{max} characters without control characters")]
    Name { max: usize },
}

fn is_lower_hex(s: &str) -> bool {
    s.bytes()
        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Stable 12-char lowercase hex identifier for a saved proxy in the library.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ProxyId(String);

impl ProxyId {
    pub fn generate(rng: &mut impl Rng) -> Self {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let s: String = (0..PROXY_ID_LEN)
            .map(|_| char::from(HEX[rng.random_range(0..16)]))
            .collect();
        Self(s)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ProxyId {
    type Error = ProxyLibraryError;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        if s.len() == PROXY_ID_LEN && is_lower_hex(&s) {
            Ok(Self(s))
        } else {
            Err(ProxyLibraryError::Id)
        }
    }
}

impl TryFrom<&str> for ProxyId {
    type Error = ProxyLibraryError;

    fn try_from(s: &str) -> Result<Self, Self::Error> {
        Self::try_from(s.to_owned())
    }
}

impl From<ProxyId> for String {
    fn from(id: ProxyId) -> Self {
        id.0
    }
}

impl fmt::Display for ProxyId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Validates an optional user-assigned label for a saved proxy.
pub fn check_proxy_name(name: &str) -> Result<String, ProxyLibraryError> {
    let trimmed = name.trim();
    let count = trimmed.chars().count();
    if (1..=PROXY_NAME_MAX).contains(&count) && !trimmed.chars().any(char::is_control) {
        Ok(trimmed.to_owned())
    } else {
        Err(ProxyLibraryError::Name { max: PROXY_NAME_MAX })
    }
}

/// Canonical deduplication key for a proxy: `(kind, host_lower, port, user)`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ProxyKey {
    pub kind: ProxyKind,
    pub host: String,
    pub port: u16,
    pub user: Option<String>,
}

impl ProxyKey {
    pub fn new(kind: ProxyKind, host: &str, port: u16, user: Option<&str>) -> Self {
        Self {
            kind,
            host: host.to_ascii_lowercase(),
            port,
            user: user.map(str::to_owned),
        }
    }
}

/// Last reachability and exit-location check recorded for a proxy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProxyCheck {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ip: Option<IpAddr>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    pub rtt_ms: u32,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    pub checked_at: u64,
}

/// A proxy saved in the shared library (`proxies.json`). Its password lives in
/// the secret vault under `anclav.proxy` / `<scope>.<id>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedProxy {
    pub id: ProxyId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub kind: ProxyKind,
    pub proxy: PublicProxy,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_check: Option<ProxyCheck>,
}

impl SavedProxy {
    /// Canonical key used to deduplicate proxies across manual saves and bulk imports.
    pub fn key(&self) -> ProxyKey {
        ProxyKey::new(
            self.kind,
            &self.proxy.host,
            self.proxy.port,
            self.proxy.user.as_deref(),
        )
    }

    /// `host:port`, with an IPv6 address in brackets.
    pub fn endpoint(&self) -> String {
        if self.proxy.host.contains(':') {
            format!("[{}]:{}", self.proxy.host, self.proxy.port)
        } else {
            format!("{}:{}", self.proxy.host, self.proxy.port)
        }
    }

    /// The concrete public exit (HTTP or SOCKS5) this saved proxy resolves to.
    pub fn public_exit(&self) -> PublicExit {
        match self.kind {
            ProxyKind::Http => PublicExit::Http(self.proxy.clone()),
            ProxyKind::Socks5 => PublicExit::Socks5(self.proxy.clone()),
        }
    }

    /// Joins this saved proxy with its password from the vault into a concrete [`Exit`].
    pub fn join(&self, password: Option<String>) -> Result<Exit, ExitError> {
        let auth = match (&self.proxy.user, password) {
            (None, _) => None,
            (Some(user), Some(password)) => Some(Credentials {
                user: user.clone(),
                password,
            }),
            (Some(_), None) => return Err(ExitError::SecretMissing("the proxy's password")),
        };
        let proxy = Proxy::new(&self.proxy.host, self.proxy.port, auth)?.with_names(self.proxy.names);
        Ok(match self.kind {
            ProxyKind::Http => Exit::Http(proxy),
            ProxyKind::Socks5 => Exit::Socks5(proxy),
        })
    }
}

/// Secret kept in the vault for one saved proxy; never printed.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProxySecrets {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
}

impl ProxySecrets {
    pub fn is_empty(&self) -> bool {
        self.password.is_none()
    }
}

impl fmt::Debug for ProxySecrets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ProxySecrets(***)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proxy::ProxyNames;
    use rand::SeedableRng;
    use rand::rngs::StdRng;
    use std::net::Ipv4Addr;

    #[test]
    fn generated_proxy_ids_validate_and_bad_ones_are_rejected() {
        let mut rng = StdRng::seed_from_u64(42);
        for _ in 0..50 {
            let id = ProxyId::generate(&mut rng);
            assert_eq!(id.as_str().len(), PROXY_ID_LEN);
            assert_eq!(ProxyId::try_from(id.as_str()), Ok(id));
        }
        assert_eq!(ProxyId::try_from("short"), Err(ProxyLibraryError::Id));
        assert_eq!(ProxyId::try_from("ABCDEF012345"), Err(ProxyLibraryError::Id));
        assert_eq!(ProxyId::try_from("zzzzzzzzzzzz"), Err(ProxyLibraryError::Id));
        assert_eq!(ProxyId::try_from("0123456789abc"), Err(ProxyLibraryError::Id));
    }

    #[test]
    fn proxy_key_normalizes_host_case_and_saved_proxy_round_trips() {
        let id = ProxyId::try_from("0123456789ab").unwrap();
        let saved = SavedProxy {
            id,
            name: Some("Frankfurt".into()),
            kind: ProxyKind::Socks5,
            proxy: PublicProxy {
                host: "Proxy.Example".into(),
                port: 1080,
                user: Some("alice".into()),
                names: ProxyNames::Proxy,
            },
            last_check: Some(ProxyCheck {
                ip: Some(IpAddr::V4(Ipv4Addr::new(1, 2, 3, 4))),
                country: Some("DE".into()),
                rtt_ms: 42,
                ok: true,
                why: None,
                checked_at: 1_700_000_000,
            }),
        };
        assert_eq!(
            saved.key(),
            ProxyKey::new(ProxyKind::Socks5, "proxy.example", 1080, Some("alice"))
        );
        let json = serde_json::to_string(&saved).unwrap();
        assert_eq!(serde_json::from_str::<SavedProxy>(&json).unwrap(), saved);
        let exit = saved.join(Some("secret".into())).unwrap();
        assert!(matches!(exit, Exit::Socks5(_)));
        assert!(saved.join(None).is_err());
        assert_eq!(
            format!(
                "{:?}",
                ProxySecrets {
                    password: Some("s3cret".into())
                }
            ),
            "ProxySecrets(***)"
        );
    }

    #[test]
    fn proxy_names_reject_empty_control_and_overlong() {
        assert_eq!(check_proxy_name("  Berlin 1 "), Ok("Berlin 1".into()));
        assert!(check_proxy_name("   ").is_err());
        assert!(check_proxy_name("bad\nname").is_err());
        assert!(check_proxy_name(&"a".repeat(PROXY_NAME_MAX + 1)).is_err());
    }
}
