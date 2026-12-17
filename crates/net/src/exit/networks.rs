//! The host's own networks, from its interfaces, re-read now and then: public
//! addresses on a LAN (or a public address on the host itself) are not private
//! either. Both families: a proxy on this computer or its LAN is often reached
//! over a global IPv6 address (ADR 0035).

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::policy::{self, Refusal};

/// How long the list of the host's networks is trusted before it is read again: a
/// second, so a network the host just joined counts at once.
const NETWORKS_FRESH: Duration = Duration::from_secs(1);

/// One IPv4 network the host is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Network {
    pub addr: Ipv4Addr,
    pub mask: Ipv4Addr,
}

impl Network {
    fn contains(self, ip: Ipv4Addr) -> bool {
        let m = u32::from(self.mask);
        u32::from(ip) & m == u32::from(self.addr) & m
    }
}

/// One IPv6 network the host is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Network6 {
    pub addr: Ipv6Addr,
    pub mask: Ipv6Addr,
}

impl Network6 {
    fn contains(self, ip: Ipv6Addr) -> bool {
        let m = u128::from(self.mask);
        u128::from(ip) & m == u128::from(self.addr) & m
    }
}

/// Shortest prefix taken as a network. VPN interfaces often report a very wide mask
/// (/8, or none at all), which would make a good part of the internet "the host's
/// network": for those the interface's own address is what counts.
const SHORTEST_PREFIX: u32 = 16;
/// The same for IPv6: a LAN is a /64; anything wider counts as that /64.
const SHORTEST_PREFIX_V6: u32 = 64;

fn sane_mask(mask: Ipv4Addr) -> Ipv4Addr {
    if u32::from(mask).leading_ones() < SHORTEST_PREFIX {
        Ipv4Addr::BROADCAST
    } else {
        mask
    }
}

fn sane_mask_v6(mask: Ipv6Addr) -> Ipv6Addr {
    if u128::from(mask).leading_ones() < SHORTEST_PREFIX_V6 {
        Ipv6Addr::from(u128::MAX << (128 - SHORTEST_PREFIX_V6))
    } else {
        mask
    }
}

type Networks = (Vec<Network>, Vec<Network6>);

static NETWORKS: Mutex<Option<(Instant, Networks)>> = Mutex::new(None);
/// Counts the times the host's networks were seen to change (another Wi-Fi, a VPN
/// up or down): the exit's own address may have changed with them (ADR 0035).
static MOVES: AtomicU64 = AtomicU64::new(0);

/// The networks as a comparable set: each IPv4 network with the host's own address
/// on it (another café on the same `192.168.1.0/24` usually hands out another
/// address), and each IPv6 network's prefix, not the address on it, so a new
/// temporary IPv6 address in the same network is no move. The default gateway's
/// identity and a sleep are watched apart (`exit::moves`).
type Shape = (Vec<(u32, u32)>, Vec<(u128, u128)>);

fn shape(nets: &Networks) -> Shape {
    let mut v4: Vec<_> = nets
        .0
        .iter()
        .map(|n| (u32::from(n.addr), u32::from(n.mask)))
        .collect();
    let mut v6: Vec<_> = nets
        .1
        .iter()
        .map(|n| (u128::from(n.addr) & u128::from(n.mask), u128::from(n.mask)))
        .collect();
    v4.sort_unstable();
    v4.dedup();
    v6.sort_unstable();
    v6.dedup();
    (v4, v6)
}

/// How many times the host's networks changed so far (they are read again first
/// when stale): a guard that saw another count learns the exit's address again.
/// The first call starts the watch on the default gateway and on sleeps.
pub fn generation() -> u64 {
    super::moves::watch();
    let _ = read();
    MOVES.load(Ordering::Relaxed)
}

/// Counts a move seen elsewhere (another default gateway, a wake from sleep).
pub(crate) fn moved() {
    MOVES.fetch_add(1, Ordering::Relaxed);
}

fn read() -> Networks {
    let mut cache = NETWORKS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((at, nets)) = cache.as_ref()
        && at.elapsed() < NETWORKS_FRESH
    {
        return nets.clone();
    }
    let mut nets: Networks = (Vec::new(), Vec::new());
    for i in if_addrs::get_if_addrs().unwrap_or_default() {
        match i.addr {
            if_addrs::IfAddr::V4(v4) => nets.0.push(Network {
                addr: v4.ip,
                mask: sane_mask(v4.netmask),
            }),
            if_addrs::IfAddr::V6(v6) => nets.1.push(Network6 {
                addr: v6.ip,
                mask: sane_mask_v6(v6.netmask),
            }),
        }
    }
    if cache.as_ref().is_some_and(|(_, old)| shape(old) != shape(&nets)) {
        MOVES.fetch_add(1, Ordering::Relaxed);
    }
    *cache = Some((Instant::now(), nets.clone()));
    nets
}

/// The host's IPv4 networks, from its interfaces.
pub fn host_networks() -> Vec<Network> {
    read().0
}

/// The host's IPv6 networks, from its interfaces.
pub fn host_networks6() -> Vec<Network6> {
    read().1
}

/// `None` when the host may connect to `ip` for the guest: the fixed rules, the
/// host's IPv6 networks, and the IPv4 rules (with `networks`) for every IPv4
/// address `ip` leads to.
pub fn check6(ip: Ipv6Addr, networks: &[Network], networks6: &[Network6]) -> Option<Refusal> {
    policy::embedded_v4(ip)
        .into_iter()
        .find_map(|v4| check(v4, networks))
        .or_else(|| policy::check_v6(ip))
        .or_else(|| {
            networks6
                .iter()
                .any(|n| n.contains(ip))
                .then_some(Refusal::HostNetwork)
        })
}

/// `None` when the host may connect to `ip` for the guest.
pub fn check(ip: Ipv4Addr, networks: &[Network]) -> Option<Refusal> {
    policy::check_v4(ip).or_else(|| {
        networks
            .iter()
            .any(|n| n.contains(ip))
            .then_some(Refusal::HostNetwork)
    })
}

/// Whether an address belongs to the host or a network it is on (`networks` and
/// the host's IPv6 networks).
pub fn is_local(ip: IpAddr, networks: &[Network]) -> bool {
    is_local_in(ip, networks, &read().1)
}

/// Whether `ip` is in `v4`, `v6` or a range no exit may reach.
pub fn is_local_in(ip: IpAddr, v4: &[Network], v6: &[Network6]) -> bool {
    match ip {
        IpAddr::V4(a) => check(a, v4).is_some(),
        IpAddr::V6(a) => {
            a.to_ipv4_mapped().is_some_and(|m| check(m, v4).is_some())
                || policy::check_ip(ip).is_some()
                || v6.iter().any(|n| n.contains(a))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_address_on_the_same_range_is_a_move_a_new_temporary_ipv6_one_is_not() {
        let net = |a: &str| Network {
            addr: a.parse().unwrap(),
            mask: "255.255.255.0".parse().unwrap(),
        };
        let net6 = |a: &str| Network6 {
            addr: a.parse().unwrap(),
            mask: sane_mask_v6(Ipv6Addr::UNSPECIFIED),
        };
        let home: Networks = (vec![net("192.168.1.23")], vec![net6("2a02:810d::23")]);
        let cafe: Networks = (vec![net("192.168.1.57")], vec![net6("2a02:810d::23")]);
        let rotated: Networks = (vec![net("192.168.1.23")], vec![net6("2a02:810d::9f")]);
        assert_ne!(shape(&home), shape(&cafe));
        assert_eq!(shape(&home), shape(&rotated));
    }

    #[test]
    fn a_global_ipv6_address_on_the_hosts_lan_is_local() {
        let lan = [Network6 {
            addr: "2a02:810d:4b3f:1200::7".parse().unwrap(),
            mask: sane_mask_v6("ffff:ffff:ffff:ff00::".parse().unwrap()),
        }];
        assert!(is_local_in("2a02:810d:4b3f:1200::5".parse().unwrap(), &[], &lan));
        assert!(!is_local_in("2a02:810d:4b3f:1201::5".parse().unwrap(), &[], &lan));
        assert!(!is_local_in("2606:4700::1111".parse().unwrap(), &[], &lan));
        assert!(is_local_in("::1".parse().unwrap(), &[], &[]));
    }

    #[test]
    fn interface_masks_are_kept_sane() {
        assert_eq!(sane_mask(Ipv4Addr::UNSPECIFIED), Ipv4Addr::BROADCAST);
        assert_eq!(
            sane_mask("255.255.0.0".parse().unwrap()).to_string(),
            "255.255.0.0"
        );
        assert_eq!(
            sane_mask_v6(Ipv6Addr::UNSPECIFIED).to_string(),
            "ffff:ffff:ffff:ffff::"
        );
        let (v4, v6) = read();
        assert!(
            v4.iter()
                .all(|n| u32::from(n.mask).leading_ones() >= SHORTEST_PREFIX)
        );
        assert!(
            v6.iter()
                .all(|n| u128::from(n.mask).leading_ones() >= SHORTEST_PREFIX_V6)
        );
        assert!(v4.iter().any(|n| n.addr.is_loopback()), "{v4:?}");
    }
}
