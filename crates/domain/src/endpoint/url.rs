//! An endpoint's URL and where its server is: on the internet (https, reached
//! through the exit), on this computer or in its network (http, reached through a
//! local route the profile opens for it, ADR 0016).

use std::net::{IpAddr, Ipv4Addr};

use serde::{Deserialize, Serialize};

use super::EndpointError;
use crate::ip_class::{IpClass, classify_v4, is_public_v4};

const URL_MAX: usize = 256;
const LABEL_MAX: usize = 63;

/// Where an endpoint's server is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    Internet,
    ThisComputer,
    MyNetwork,
}

/// `https://host[:port][/path]` on a public host, or `http://address:port[/path]` on
/// this computer's loopback or a private network; without a trailing `/`, a
/// login, a query or a fragment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct EndpointUrl(String);

impl EndpointUrl {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn rest(&self) -> &str {
        self.0
            .strip_prefix("https://")
            .or_else(|| self.0.strip_prefix("http://"))
            .unwrap_or(&self.0)
    }

    fn authority(&self) -> &str {
        let rest = self.rest();
        rest.split('/').next().unwrap_or(rest)
    }

    /// The host, as the block list compares it.
    pub fn host(&self) -> &str {
        let a = self.authority();
        a.rsplit_once(':').map_or(a, |(h, _)| h)
    }

    pub fn port(&self) -> Option<u16> {
        self.authority()
            .rsplit_once(':')
            .and_then(|(_, p)| p.parse().ok())
    }

    /// The path, with its leading `/`, or empty.
    pub fn path(&self) -> &str {
        let rest = self.rest();
        rest.find('/').map_or("", |i| &rest[i..])
    }

    pub fn reach(&self) -> Reach {
        match self.host().parse::<Ipv4Addr>() {
            _ if self.0.starts_with("https://") => Reach::Internet,
            Ok(ip) if ip.is_loopback() => Reach::ThisComputer,
            _ => Reach::MyNetwork,
        }
    }
}

impl TryFrom<String> for EndpointUrl {
    type Error = EndpointError;
    fn try_from(s: String) -> Result<Self, EndpointError> {
        let bad = || EndpointError::BadUrl(s.clone());
        let trimmed = s.trim().trim_end_matches('/');
        let (secure, rest) = match (trimmed.strip_prefix("https://"), trimmed.strip_prefix("http://")) {
            (Some(rest), _) => (true, rest),
            (None, Some(rest)) => (false, rest),
            (None, None) => return Err(bad()),
        };
        let plain = trimmed.len() <= URL_MAX
            && rest
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._~/:%".contains(&b));
        if !plain {
            return Err(bad());
        }
        let (authority, path) = rest.split_once('/').map_or((rest, ""), |(a, p)| (a, p));
        let (host, port) = authority
            .rsplit_once(':')
            .map_or((authority, None), |(h, p)| (h, Some(p)));
        if port.is_some_and(|p| p.parse::<u16>().map_or(true, |n| n == 0)) || path.contains("//") {
            return Err(bad());
        }
        let mut host = host.to_ascii_lowercase();
        let local_name = host == "localhost" || [".localhost", ".local"].iter().any(|s| host.ends_with(s));
        let address = host.parse::<IpAddr>().ok();
        if secure {
            if address.is_some_and(not_public) || local_name {
                return Err(EndpointError::Local(host));
            }
            if address.is_none() && !dns_name(&host) {
                return Err(bad());
            }
        } else {
            // Plain http only to a server of this computer or its network, by
            // address and with its port.
            if host == "localhost" {
                host = Ipv4Addr::LOCALHOST.to_string();
            }
            let ok = port.is_some()
                && matches!(
                    host.parse::<Ipv4Addr>(),
                    Ok(ip) if matches!(classify_v4(ip), IpClass::Loopback | IpClass::Private)
                );
            if !ok {
                return Err(EndpointError::Plain(s.clone()));
            }
        }
        let scheme = if secure { "https" } else { "http" };
        let port = port.map(|p| format!(":{p}")).unwrap_or_default();
        let path = if path.is_empty() {
            String::new()
        } else {
            format!("/{path}")
        };
        Ok(Self(format!("{scheme}://{host}{port}{path}")))
    }
}

/// An address the exit never reaches: any non-public IANA IPv4 range, or any
/// IPv6 (the machine has none).
fn not_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => !is_public_v4(v4),
        IpAddr::V6(_) => true,
    }
}

/// Two or more labels of letters, digits and inner `-`.
fn dns_name(host: &str) -> bool {
    host.contains('.')
        && host.split('.').all(|l| {
            (1..=LABEL_MAX).contains(&l.len())
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

impl From<EndpointUrl> for String {
    fn from(u: EndpointUrl) -> Self {
        u.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn https_rejects_cgnat_benchmark_reserved_and_special_use_ips() {
        for bad in [
            "https://100.64.0.1/v1",
            "https://100.127.255.254/v1",
            "https://198.18.0.5/v1",
            "https://198.19.255.1/v1",
            "https://240.0.0.1/v1",
            "https://0.1.2.3/v1",
            "https://224.0.0.1/v1",
            "https://192.0.0.170/v1",
            "https://203.0.113.1/v1",
            "https://127.0.0.1/v1",
            "https://10.0.0.1/v1",
            "https://169.254.169.254/v1",
        ] {
            assert!(
                matches!(
                    EndpointUrl::try_from(bad.to_owned()),
                    Err(EndpointError::Local(_))
                ),
                "expected Local error for {bad}"
            );
        }
        assert!(EndpointUrl::try_from("https://93.184.215.14/v1".to_owned()).is_ok());
        assert!(EndpointUrl::try_from("http://127.0.0.1:11434/v1".to_owned()).is_ok());
        assert!(EndpointUrl::try_from("http://192.168.1.10:8080/v1".to_owned()).is_ok());
    }
}
