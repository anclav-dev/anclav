//! A WireGuard exit, read from a wg-quick `.conf` file and checked strictly. The
//! private and preshared keys are secrets: `Display` and `Debug` never show them.

use std::fmt;
use std::net::Ipv4Addr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

mod conf;
mod key;

pub use key::WgKey;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum WireGuardError {
    #[error("line {0}: not a section, a key = value pair or a comment")]
    Line(usize),
    #[error("line {0}: unknown key {1}")]
    UnknownKey(usize, String),
    #[error("line {0}: {1} outside a section")]
    NoSection(usize, String),
    #[error("{0} is given twice")]
    Twice(&'static str),
    #[error("{0} is missing")]
    Missing(&'static str),
    #[error("{0} is not a WireGuard key (44 characters of base64)")]
    Key(&'static str),
    #[error("{0}: not an address with an optional /prefix")]
    Address(&'static str),
    #[error("Endpoint must be host:port")]
    Endpoint,
    #[error("{0} must be a number in range")]
    Number(&'static str),
    #[error("the configuration has more than one [Peer]; one peer is supported for now")]
    ManyPeers,
    #[error("{0} has no IPv4 entry; this exit offers IPv4 only")]
    NoIpv4(&'static str),
}

/// An IPv4 network, `a.b.c.d/n`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ipv4Net {
    pub addr: Ipv4Addr,
    pub prefix: u8,
}

/// Where the peer is reached from the host: a name or an address, and a port.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WgEndpoint {
    pub host: String,
    pub port: u16,
}

impl fmt::Display for WgEndpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.host.contains(':') {
            write!(f, "[{}]:{}", self.host, self.port)
        } else {
            write!(f, "{}:{}", self.host, self.port)
        }
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireGuard {
    pub private_key: WgKey,
    /// The tunnel address the guest's traffic leaves with.
    pub address: Ipv4Net,
    /// Resolvers reached through the tunnel; empty means the default one.
    pub dns: Vec<Ipv4Addr>,
    pub mtu: Option<u16>,
    pub peer_public_key: WgKey,
    pub preshared_key: Option<WgKey>,
    pub endpoint: WgEndpoint,
    pub allowed_ips: Vec<Ipv4Net>,
    pub keepalive_s: Option<u16>,
}

/// Inside the tunnel when the configuration names no resolver (Quad9).
pub const DEFAULT_TUNNEL_DNS: Ipv4Addr = Ipv4Addr::new(9, 9, 9, 9);
/// wg-quick's default; WireGuard's own overhead on a 1500-byte path.
pub const DEFAULT_TUNNEL_MTU: u16 = 1420;
pub(super) const MTU_RANGE: std::ops::RangeInclusive<u16> = 1280..=1500;

impl WireGuard {
    pub fn dns_or_default(&self) -> Vec<Ipv4Addr> {
        if self.dns.is_empty() {
            vec![DEFAULT_TUNNEL_DNS]
        } else {
            self.dns.clone()
        }
    }

    pub fn mtu(&self) -> u16 {
        self.mtu.unwrap_or(DEFAULT_TUNNEL_MTU)
    }
}

/// Only what may be shown: the endpoint, the address and the peer's public key.
impl fmt::Debug for WireGuard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WireGuard")
            .field("endpoint", &self.endpoint.to_string())
            .field("address", &self.address)
            .field("peer", &self.peer_public_key.to_string())
            .finish_non_exhaustive()
    }
}

impl fmt::Display for WireGuard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "wireguard {} (address {}, peer {})",
            self.endpoint, self.address.addr, self.peer_public_key
        )
    }
}

/// Keys of wg-quick and `wg` that change nothing for this exit (scripts, routing
/// tables, a fixed listening port).
pub(super) const IGNORED_KEYS: [&str; 9] = [
    "listenport",
    "table",
    "fwmark",
    "saveconfig",
    "preup",
    "postup",
    "predown",
    "postdown",
    "name",
];
