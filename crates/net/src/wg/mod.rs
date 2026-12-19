//! The WireGuard exit: a packet exit. The guest's IPv4 packets go through a userspace
//! WireGuard tunnel (boringtun) as they are, with only their addresses rewritten:
//! the guest's address becomes the tunnel's (`nat`), and queries to the guest's
//! resolver go to the tunnel's. Nothing is terminated on the host, so UDP (QUIC),
//! pings and the guest's own TCP behaviour pass through.

mod flows;
pub(crate) mod locate;
pub(crate) mod nat;
mod path;
pub(crate) mod tunnel;

use std::fmt;
use std::net::Ipv4Addr;

use zeroize::{Zeroize, ZeroizeOnDrop};

pub use path::{PacketPath, Verdict};

/// A tunnel's settings, checked where they are made.
#[derive(Clone, PartialEq, Eq)]
pub struct WgConfig {
    keys: WgKeys,
    address: Ipv4Addr,
    dns: Vec<Ipv4Addr>,
    mtu: u16,
    endpoint: (String, u16),
    allowed: Vec<(Ipv4Addr, u8)>,
    keepalive_s: Option<u16>,
}

/// Keys of a tunnel; never printed and zeroized on drop.
#[derive(Clone, PartialEq, Eq)]
pub struct WgKeys {
    pub private_key: [u8; 32],
    pub peer_public_key: [u8; 32],
    pub preshared_key: Option<[u8; 32]>,
}

impl Drop for WgKeys {
    fn drop(&mut self) {
        self.private_key.zeroize();
        self.preshared_key.zeroize();
    }
}

impl ZeroizeOnDrop for WgKeys {}

impl fmt::Debug for WgKeys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("WgKeys(***)")
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("bad WireGuard settings: {0}")]
pub struct WgConfigError(&'static str);

/// The smallest MTU IPv4 allows a link, and the largest a guest gets.
const MTU_RANGE: std::ops::RangeInclusive<u16> = 576..=1500;

impl WgConfig {
    pub fn new(
        keys: WgKeys,
        address: Ipv4Addr,
        dns: Vec<Ipv4Addr>,
        mtu: u16,
        endpoint: (String, u16),
        allowed: Vec<(Ipv4Addr, u8)>,
        keepalive_s: Option<u16>,
    ) -> Result<Self, WgConfigError> {
        if dns.is_empty() {
            return Err(WgConfigError("no resolver"));
        }
        if allowed.is_empty() || allowed.iter().any(|(_, p)| *p > 32) {
            return Err(WgConfigError("allowed addresses"));
        }
        if !MTU_RANGE.contains(&mtu) {
            return Err(WgConfigError("MTU"));
        }
        if endpoint.0.is_empty() || endpoint.1 == 0 {
            return Err(WgConfigError("endpoint"));
        }
        Ok(Self {
            keys,
            address,
            dns,
            mtu,
            endpoint,
            allowed,
            keepalive_s,
        })
    }

    /// How the exit appears in the connection log.
    pub fn label(&self) -> String {
        format!("wireguard {}:{}", self.endpoint.0, self.endpoint.1)
    }

    /// Whether the tunnel carries packets for `ip` (its `AllowedIPs`).
    pub(crate) fn allows(&self, ip: Ipv4Addr) -> bool {
        self.allowed.iter().any(|&(net, prefix)| {
            let mask = u32::MAX.checked_shl(32 - u32::from(prefix)).unwrap_or(0);
            u32::from(ip) & mask == u32::from(net) & mask
        })
    }

    pub(crate) const fn address(&self) -> Ipv4Addr {
        self.address
    }

    pub(crate) fn dns(&self) -> &[Ipv4Addr] {
        &self.dns
    }

    pub(crate) const fn mtu(&self) -> u16 {
        self.mtu
    }
}

impl fmt::Debug for WgConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WgConfig")
            .field("endpoint", &self.endpoint)
            .field("address", &self.address)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn config(endpoint_port: u16) -> WgConfig {
        let keys = WgKeys {
            private_key: [1; 32],
            peer_public_key: [2; 32],
            preshared_key: None,
        };
        WgConfig::new(
            keys,
            Ipv4Addr::new(10, 66, 0, 2),
            vec![Ipv4Addr::new(10, 66, 0, 1)],
            1420,
            ("127.0.0.1".into(), endpoint_port),
            vec![(Ipv4Addr::UNSPECIFIED, 0)],
            None,
        )
        .unwrap()
    }

    #[test]
    fn allowed_addresses_route_like_wireguard() {
        let mut c = config(1);
        assert!(c.allows(Ipv4Addr::new(1, 2, 3, 4)));
        c.allowed = vec![(Ipv4Addr::new(10, 66, 0, 0), 16)];
        assert!(c.allows(Ipv4Addr::new(10, 66, 9, 9)));
        assert!(!c.allows(Ipv4Addr::new(1, 2, 3, 4)));
    }

    #[test]
    fn settings_are_checked_and_keys_never_printed() {
        let c = config(1);
        assert!(!format!("{c:?}").contains("[1, 1"));
        let keys = WgKeys {
            private_key: [1; 32],
            peer_public_key: [2; 32],
            preshared_key: None,
        };
        let bad = WgConfig::new(
            keys,
            Ipv4Addr::LOCALHOST,
            vec![],
            1420,
            ("h".into(), 1),
            vec![],
            None,
        );
        assert_eq!(bad.unwrap_err(), WgConfigError("no resolver"));
    }
}
