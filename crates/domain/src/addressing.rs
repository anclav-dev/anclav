//! The guest's IPv4 network, as the host side offers it.

use std::net::Ipv4Addr;

use serde::{Deserialize, Serialize};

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
}
