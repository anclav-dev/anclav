//! The guest's IPv4 network, as the host side offers it.

use std::net::Ipv4Addr;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::ids::MachineId;

pub(crate) const ETHERNET_MTU: u16 = 1500;

fn ethernet_mtu() -> u16 {
    ETHERNET_MTU
}

/// The guest's IPv4 network. The host side answers as its gateway and resolver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuestAddressing {
    pub address: Ipv4Addr,
    pub prefix_len: u8,
    pub gateway: Ipv4Addr,
    pub dns: Ipv4Addr,
    #[serde(default = "ethernet_mtu")]
    pub mtu: u16,
}

impl GuestAddressing {
    /// The same network with the MTU the exit needs.
    #[must_use]
    pub fn with_mtu(self, mtu: u16) -> Self {
        Self { mtu, ..self }
    }
}

impl GuestAddressing {
    /// QEMU's user-mode network, the one countless development and cloud VMs have
    /// (ADR 0003, ADR 0004).
    pub const QEMU_USER: Self = Self {
        address: Ipv4Addr::new(10, 0, 2, 15),
        prefix_len: 24,
        gateway: Ipv4Addr::new(10, 0, 2, 2),
        dns: Ipv4Addr::new(10, 0, 2, 3),
        mtu: ETHERNET_MTU,
    };

    /// Deterministically derives an RFC 1918 `/24` guest subnet for a profile,
    /// avoiding common home and virtual-network defaults (`10.0.2.0/24`,
    /// `172.17.0.0/16`, `192.168.0.0/24`, `192.168.1.0/24`, `192.168.5.0/24`,
    /// `192.168.64.0/24`, `192.168.122.0/24`, `192.168.127.0/24`).
    #[must_use]
    pub fn for_profile(profile_id: &str, machine_id: &MachineId) -> Self {
        let mut h = Sha256::new();
        h.update(profile_id.as_bytes());
        h.update(b":");
        h.update(machine_id.as_str().as_bytes());
        let d = h.finalize();
        Self::from_seed([d[0], d[1], d[2], d[3]])
    }

    fn from_seed(d: [u8; 4]) -> Self {
        let (a, b, c) = match d[0] % 3 {
            0 => (10, 16 + (d[1] % 224), 1 + (d[2] % 254)),
            1 => (172, 18 + (d[1] % 14), 1 + (d[2] % 254)),
            _ => {
                let mut third = 1 + (d[2] % 254);
                if matches!(third, 1 | 5 | 64 | 122 | 127) {
                    third += 1;
                }
                (192, 168, third)
            }
        };
        let host = 10 + (d[3] % 231);
        Self {
            address: Ipv4Addr::new(a, b, c, host),
            prefix_len: 24,
            gateway: Ipv4Addr::new(a, b, c, 1),
            dns: Ipv4Addr::new(a, b, c, 2),
            mtu: ETHERNET_MTU,
        }
    }
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    #[test]
    fn for_profile_picks_valid_distinct_rfc1918_subnets() {
        let mut rng = StdRng::seed_from_u64(42);
        let mut saw_10 = false;
        let mut saw_172 = false;
        let mut saw_192 = false;
        let mut prev = None;
        let mut distinct = 0usize;

        for i in 0..500 {
            let id = format!("profile-{i}");
            let mid = MachineId::generate(&mut rng);
            let net = GuestAddressing::for_profile(&id, &mid);
            assert_eq!(net, GuestAddressing::for_profile(&id, &mid));
            assert_eq!(net.prefix_len, 24);
            assert_eq!(net.mtu, ETHERNET_MTU);

            let addr = net.address.octets();
            let gw = net.gateway.octets();
            let dns = net.dns.octets();
            assert_eq!(addr[..3], gw[..3]);
            assert_eq!(addr[..3], dns[..3]);
            assert_eq!(gw[3], 1);
            assert_eq!(dns[3], 2);
            assert!((10..=240).contains(&addr[3]));
            assert_ne!(net.gateway, net.dns);
            assert_ne!(net.gateway, net.address);
            assert_ne!(net.dns, net.address);

            let valid_pool = match (addr[0], addr[1], addr[2]) {
                (10, b, c) => {
                    saw_10 = true;
                    (16..=239).contains(&b) && (1..=254).contains(&c)
                }
                (172, b, c) => {
                    saw_172 = true;
                    (18..=31).contains(&b) && (1..=254).contains(&c)
                }
                (192, 168, c) => {
                    saw_192 = true;
                    (2..=254).contains(&c) && !matches!(c, 0 | 1 | 5 | 64 | 122 | 127)
                }
                _ => false,
            };
            assert!(valid_pool, "unexpected subnet prefix {:?}", &addr[..3]);
            assert_ne!((addr[0], addr[1], addr[2]), (10, 0, 2));

            if prev != Some(net) {
                distinct += 1;
            }
            prev = Some(net);
        }

        assert!(saw_10 && saw_172 && saw_192);
        assert!(distinct > 490);

        let mid = MachineId::generate(&mut rng);
        assert_ne!(
            GuestAddressing::for_profile("alpha", &mid),
            GuestAddressing::for_profile("beta", &mid)
        );
    }

    #[test]
    fn reserved_192_168_subnets_are_skipped() {
        for (raw, expected) in [(0u8, 2u8), (4, 6), (63, 65), (121, 123), (126, 128)] {
            let net = GuestAddressing::from_seed([2, 0, raw, 0]);
            assert_eq!(net.gateway, Ipv4Addr::new(192, 168, expected, 1));
            assert_eq!(net.dns, Ipv4Addr::new(192, 168, expected, 2));
            assert_eq!(net.address, Ipv4Addr::new(192, 168, expected, 10));
        }
    }
}
