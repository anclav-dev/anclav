//! A proxy exit: where it is, its optional login (a secret: never shown), and who
//! resolves the guest's names.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use serde::{Deserialize, Serialize};

use crate::ip_class::{IpClass, classify_ip};
use crate::network::ExitError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "ProxyFields", into = "ProxyFields")]
pub struct Proxy {
    host: String,
    port: u16,
    auth: Option<Credentials>,
    names: ProxyNames,
}

/// Who resolves the guest's names for a proxy exit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyNames {
    /// The proxy resolves them: no name is looked up on the host.
    #[default]
    Proxy,
    /// The host resolves them and gives the proxy checked addresses: for a proxy on
    /// the host or its network, which could otherwise reach the host's loopback for
    /// a name like localtest.me.
    Host,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Credentials {
    pub user: String,
    pub password: String,
}

/// How a proxy is stored; checked on the way in.
#[derive(Serialize, Deserialize)]
struct ProxyFields {
    host: String,
    port: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    user: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    password: Option<String>,
    #[serde(default)]
    names: ProxyNames,
}

const HOST_MAX: usize = 253;
/// SOCKS5 carries user and password with one length byte each.
const CREDENTIAL_MAX: usize = 255;

impl Proxy {
    pub fn new(host: &str, port: u16, auth: Option<Credentials>) -> Result<Self, ExitError> {
        check_host(host)?;
        if port == 0 {
            return Err(ExitError::Port);
        }
        if let Some(c) = &auth {
            check_credential(&c.user)?;
            check_credential(&c.password)?;
        }
        Ok(Self {
            host: host.to_ascii_lowercase(),
            port,
            auth,
            names: ProxyNames::Proxy,
        })
    }

    #[must_use]
    pub fn with_names(self, names: ProxyNames) -> Self {
        Self { names, ..self }
    }

    pub fn names(&self) -> ProxyNames {
        self.names
    }

    /// Whether the proxy's own address is the host or a private network (a proxy
    /// running on this machine or next to it).
    pub fn is_local(&self) -> bool {
        is_local_host(&self.host)
    }
    pub fn host(&self) -> &str {
        &self.host
    }
    pub fn port(&self) -> u16 {
        self.port
    }
    pub fn auth(&self) -> Option<&Credentials> {
        self.auth.as_ref()
    }
}

pub(crate) fn check_host(host: &str) -> Result<(), ExitError> {
    if host.parse::<Ipv4Addr>().is_ok() || host.parse::<Ipv6Addr>().is_ok() {
        return Ok(());
    }
    let ok = (1..=HOST_MAX).contains(&host.len())
        && host.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        });
    if ok { Ok(()) } else { Err(ExitError::Host) }
}

pub(crate) fn check_credential(s: &str) -> Result<(), ExitError> {
    if (1..=CREDENTIAL_MAX).contains(&s.len()) && !s.chars().any(char::is_control) {
        Ok(())
    } else {
        Err(ExitError::Credentials)
    }
}

impl TryFrom<ProxyFields> for Proxy {
    type Error = ExitError;
    fn try_from(f: ProxyFields) -> Result<Self, ExitError> {
        let auth = match (f.user, f.password) {
            (None, None) => None,
            (Some(user), Some(password)) => Some(Credentials { user, password }),
            _ => return Err(ExitError::Credentials),
        };
        Ok(Self::new(&f.host, f.port, auth)?.with_names(f.names))
    }
}

impl From<Proxy> for ProxyFields {
    fn from(p: Proxy) -> Self {
        let (user, password) = p.auth.map(|c| (c.user, c.password)).unzip();
        Self {
            host: p.host,
            port: p.port,
            user,
            password,
            names: p.names,
        }
    }
}

impl fmt::Debug for Credentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Credentials")
            .field("user", &self.user)
            .field("password", &"***")
            .finish()
    }
}

impl fmt::Display for Proxy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(c) = &self.auth {
            write!(f, "{}:***@", c.user)?;
        }
        if self.host.contains(':') {
            write!(f, "[{}]:{}", self.host, self.port)
        } else {
            write!(f, "{}:{}", self.host, self.port)
        }
    }
}

/// Whether a proxy's host is this machine or a private network.
pub(crate) fn is_local_host(host: &str) -> bool {
    match host.parse::<IpAddr>() {
        Ok(ip) => matches!(
            classify_ip(ip),
            IpClass::Loopback | IpClass::Private | IpClass::LinkLocal
        ),
        Err(_) => host == "localhost" || host.rsplit('.').next() == Some("local"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_go_through_the_proxy_unless_the_host_is_chosen() {
        let proxy = Proxy::new("1.2.3.4", 1080, None).unwrap();
        assert_eq!(proxy.names(), ProxyNames::Proxy);
        assert_eq!(ProxyNames::default(), ProxyNames::Proxy);
        // A proxy stored before the choice existed reads the same.
        let stored: Proxy = serde_json::from_str(r#"{"host":"1.2.3.4","port":1080}"#).unwrap();
        assert_eq!(stored.names(), ProxyNames::Proxy);
        let chosen = proxy.with_names(ProxyNames::Host);
        assert_eq!(chosen.names(), ProxyNames::Host);
    }

    #[test]
    fn local_host_classifies_loopback_private_link_local_and_mapped_ipv6() {
        for local in [
            "127.0.0.1",
            "10.0.0.5",
            "192.168.1.1",
            "169.254.1.1",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "localhost",
            "proxy.local",
        ] {
            assert!(is_local_host(local), "expected local: {local}");
        }
        for remote in [
            "1.1.1.1",
            "93.184.215.14",
            "2606:4700::1111",
            "::ffff:93.184.215.14",
        ] {
            assert!(!is_local_host(remote), "expected remote: {remote}");
        }
    }
}
