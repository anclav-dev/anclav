//! Where the Direct VPS browser may connect (W32-06): public addresses only, as a
//! microVM profile's network allows (ADR 0004, 0035). Never the server's loopback,
//! its private networks, link-local addresses (every cloud's metadata service,
//! `169.254.169.254`, `fd00:ec2::254`), CGNAT, multicast, reserved or
//! documentation ranges, an IPv6 address that carries any of those IPv4 ones, or
//! the server's own addresses (its services listen there too).

use std::fs;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use anclav_domain::{embedded_v4, is_public_v4, is_public_v6};

/// Whether the browser may connect to `ip` from this server, whose own addresses
/// are `own`.
pub(crate) fn allowed(ip: IpAddr, own: &[IpAddr]) -> bool {
    if own.contains(&ip) {
        return false;
    }
    match ip {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => {
            is_public_v6(v6)
                && embedded_v4(v6)
                    .into_iter()
                    .all(|v4| is_public_v4(v4) && !own.contains(&IpAddr::V4(v4)))
        }
    }
}

/// This server's own addresses, from the kernel: every local IPv4 address
/// (`/proc/net/fib_trie`'s `/32 host LOCAL` entries) and IPv6 address
/// (`/proc/net/if_inet6`). Read for every connection, so a change applies at once.
pub(crate) fn own_addresses() -> Vec<IpAddr> {
    let mut own = Vec::new();
    if let Ok(trie) = fs::read_to_string("/proc/net/fib_trie") {
        own.extend(local_v4(&trie).into_iter().map(IpAddr::V4));
    }
    if let Ok(v6) = fs::read_to_string("/proc/net/if_inet6") {
        own.extend(local_v6(&v6).into_iter().map(IpAddr::V6));
    }
    own.sort_unstable();
    own.dedup();
    own
}

/// The addresses `/proc/net/fib_trie` marks as this host's (`/32 host LOCAL`).
fn local_v4(trie: &str) -> Vec<Ipv4Addr> {
    let mut found = Vec::new();
    let mut last: Option<Ipv4Addr> = None;
    for line in trie.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("|-- ") {
            last = rest.trim().parse().ok();
        } else if t.contains("/32 host LOCAL")
            && let Some(ip) = last
        {
            found.push(ip);
        }
    }
    found
}

/// The addresses in `/proc/net/if_inet6` (32 hex digits first on each line).
fn local_v6(table: &str) -> Vec<Ipv6Addr> {
    table
        .lines()
        .filter_map(|line| {
            let hex = line.split_whitespace().next()?;
            u128::from_str_radix(hex, 16).ok().map(Ipv6Addr::from)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn the_servers_own_services_its_networks_and_metadata_are_refused() {
        let own = [ip("203.0.113.10"), ip("2a01:4f8::10")];
        for bad in [
            "127.0.0.1",
            "10.0.0.5",
            "172.16.1.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.100.100.200",
            "0.0.0.0",
            "224.0.0.1",
            "203.0.113.10",
            "::1",
            "::",
            "fd00:ec2::254",
            "fec0::1",
            "fe80::1",
            "::ffff:127.0.0.1",
            "::ffff:169.254.169.254",
            "::127.0.0.1",
            "64:ff9b::a9fe:a9fe",
            "2002:c0a8:101::1",
            "2001:0:4136:e378:8000:63bf:80ff:fffe",
            "2a01:4f8::10",
            "ff02::1",
        ] {
            assert!(!allowed(ip(bad), &own), "{bad}");
        }
        for good in [
            "93.184.215.14",
            "1.1.1.1",
            "2606:4700::1111",
            "::ffff:93.184.215.14",
        ] {
            assert!(allowed(ip(good), &own), "{good}");
        }
    }

    #[test]
    fn the_kernels_tables_give_the_servers_own_addresses() {
        let trie = "Main:\n  +-- 0.0.0.0/0 3 0 5\n     |-- 0.0.0.0\n        /0 universe UNICAST\n\
                    Local:\n  +-- 0.0.0.0/0 3 0 5\n     |-- 127.0.0.1\n        /32 host LOCAL\n\
                    |-- 203.0.113.10\n        /32 host LOCAL\n     |-- 203.0.113.255\n        /32 link BROADCAST\n";
        assert_eq!(
            local_v4(trie),
            [Ipv4Addr::LOCALHOST, Ipv4Addr::new(203, 0, 113, 10)]
        );
        let inet6 = "00000000000000000000000000000001 01 80 10 80       lo\n\
                     2a0104f8000000000000000000000010 02 40 00 80     eth0\n";
        assert_eq!(
            local_v6(inet6),
            [Ipv6Addr::LOCALHOST, "2a01:4f8::10".parse::<Ipv6Addr>().unwrap()]
        );
    }
}
