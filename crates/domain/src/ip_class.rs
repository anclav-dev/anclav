//! Single IANA special-use IPv4/IPv6 address classification table.
//!
//! Pure domain module (no I/O). Callers build their specific policy on top of
//! [`IpClass`] rather than repeating range checks.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// IANA special-use classification of an IPv4 or IPv6 address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpClass {
    /// Globally routable unicast address.
    Public,
    /// Loopback (`127.0.0.0/8`, `::1`).
    Loopback,
    /// Private or unique-local (`10/8`, `172.16/12`, `192.168/16`, `fc00::/7`,
    /// deprecated site-local `fec0::/10`).
    Private,
    /// Link-local (`169.254.0.0/16`, `fe80::/10`), including cloud metadata.
    LinkLocal,
    /// Shared address space / CGNAT (`100.64.0.0/10`, RFC 6598).
    SharedAddressSpace,
    /// Unspecified (`0.0.0.0`, `::`).
    Unspecified,
    /// Limited broadcast (`255.255.255.255`).
    Broadcast,
    /// Multicast (`224.0.0.0/4`, `ff00::/8`).
    Multicast,
    /// Documentation ranges (`192.0.2.0/24`, `198.51.100.0/24`, `203.0.113.0/24`,
    /// `2001:db8::/32`).
    Documentation,
    /// Benchmarking (`198.18.0.0/15`, RFC 2544).
    Benchmarking,
    /// IETF protocol assignments (`192.0.0.0/24`, RFC 6890).
    ProtocolAssignment,
    /// Reserved / non-global (`0.0.0.0/8`, `240.0.0.0/4`, NAT64 `64::/16`,
    /// deprecated IPv4-compatible `::a.b.c.d`, SIIT `::ffff:0:0:0/96`,
    /// discard-only `100::/64`).
    Reserved,
}

/// Classifies an IPv4 address against the IANA special-use registry.
pub const fn classify_v4(ip: Ipv4Addr) -> IpClass {
    let o = ip.octets();
    if ip.is_loopback() {
        IpClass::Loopback
    } else if ip.is_private() {
        IpClass::Private
    } else if ip.is_link_local() {
        IpClass::LinkLocal
    } else if o[0] == 100 && (o[1] & 0xC0) == 64 {
        IpClass::SharedAddressSpace
    } else if ip.is_unspecified() {
        IpClass::Unspecified
    } else if ip.is_broadcast() {
        IpClass::Broadcast
    } else if ip.is_multicast() {
        IpClass::Multicast
    } else if ip.is_documentation() {
        IpClass::Documentation
    } else if o[0] == 198 && (o[1] & 0xFE) == 18 {
        IpClass::Benchmarking
    } else if o[0] == 192 && o[1] == 0 && o[2] == 0 {
        IpClass::ProtocolAssignment
    } else if o[0] == 0 || o[0] >= 240 {
        IpClass::Reserved
    } else {
        IpClass::Public
    }
}

/// Classifies an IPv6 address against the IANA special-use registry.
///
/// IPv4-mapped IPv6 addresses (`::ffff:0:0/96`) are unwrapped and classified by
/// their embedded IPv4 address.
pub const fn classify_v6(ip: Ipv6Addr) -> IpClass {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return classify_v4(v4);
    }
    let s = ip.segments();
    if ip.is_loopback() {
        IpClass::Loopback
    } else if ip.is_unspecified() {
        IpClass::Unspecified
    } else if (s[0] & 0xFE00) == 0xFC00 || (s[0] & 0xFFC0) == 0xFEC0 {
        // Unique local (fc00::/7) and deprecated site-local (fec0::/10).
        IpClass::Private
    } else if (s[0] & 0xFFC0) == 0xFE80 {
        IpClass::LinkLocal
    } else if ip.is_multicast() {
        IpClass::Multicast
    } else if s[0] == 0x2001 && s[1] == 0x0db8 {
        IpClass::Documentation
    } else if s[0] == 0x0064
        || (s[0] == 0 && s[1] == 0 && s[2] == 0 && s[3] == 0 && s[4] == 0 && s[5] == 0)
        || (s[0] == 0 && s[1] == 0 && s[2] == 0 && s[3] == 0 && s[4] == 0xffff && s[5] == 0)
        || (s[0] == 0x0100 && s[1] == 0 && s[2] == 0 && s[3] == 0)
    {
        // NAT64 (64:ff9b::/96, 64:ff9b:1::/48, 64::/16), deprecated IPv4-compatible
        // (::a.b.c.d), SIIT IPv4-translated (::ffff:0:0:0/96, RFC 2765), and
        // discard-only (100::/64, RFC 6666).
        IpClass::Reserved
    } else {
        IpClass::Public
    }
}

/// Classifies an IPv4 or IPv6 address against the IANA special-use registry.
pub const fn classify_ip(ip: IpAddr) -> IpClass {
    match ip {
        IpAddr::V4(v4) => classify_v4(v4),
        IpAddr::V6(v6) => classify_v6(v6),
    }
}

/// True when `ip` is a globally routable IPv4 address (not in any special-use range).
pub const fn is_public_v4(ip: Ipv4Addr) -> bool {
    matches!(classify_v4(ip), IpClass::Public)
}

/// True when `ip` is a globally routable IPv6 address (IPv4-mapped unwrapped).
pub const fn is_public_v6(ip: Ipv6Addr) -> bool {
    matches!(classify_v6(ip), IpClass::Public)
}

/// True when `ip` is globally routable (not in any IANA special-use range).
pub const fn is_public_ip(ip: IpAddr) -> bool {
    matches!(classify_ip(ip), IpClass::Public)
}

/// The IPv4 addresses an IPv6 address carries or leads to:
/// - IPv4-mapped (`::ffff:a.b.c.d`)
/// - Deprecated IPv4-compatible (`::a.b.c.d`)
/// - SIIT IPv4-translated (`::ffff:0:a.b.c.d`, RFC 2765)
/// - NAT64 (`64:ff9b::/96` and `64:ff9b:1::/48`)
/// - 6to4 router (`2002:a.b.c.d::/48`)
/// - Teredo server and inverted client (`2001::/32`)
pub fn embedded_v4(ip: Ipv6Addr) -> Vec<Ipv4Addr> {
    let s = ip.segments();
    let pair = |hi: u16, lo: u16| Ipv4Addr::from((u32::from(hi) << 16) | u32::from(lo));
    let last = pair(s[6], s[7]);
    let compatible = s[..6].iter().all(|x| *x == 0) && !ip.is_unspecified() && !ip.is_loopback();
    let siit = s[..4].iter().all(|x| *x == 0) && s[4] == 0xffff && s[5] == 0;
    let nat64 = s[0] == 0x0064 && s[1] == 0xff9b && (s[2] == 1 || s[2..6].iter().all(|x| *x == 0));
    if let Some(v4) = ip.to_ipv4_mapped() {
        vec![v4]
    } else if compatible || siit || nat64 {
        vec![last]
    } else if s[0] == 0x2002 {
        vec![pair(s[1], s[2])]
    } else if s[0] == 0x2001 && s[1] == 0 {
        vec![pair(s[2], s[3]), pair(!s[6], !s[7])]
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn classifies_all_iana_special_use_ipv4_ranges() {
        for (addr, expected) in [
            ("127.0.0.1", IpClass::Loopback),
            ("127.255.255.254", IpClass::Loopback),
            ("10.0.0.1", IpClass::Private),
            ("172.16.0.1", IpClass::Private),
            ("172.31.255.254", IpClass::Private),
            ("192.168.1.1", IpClass::Private),
            ("169.254.169.254", IpClass::LinkLocal),
            ("100.64.0.1", IpClass::SharedAddressSpace),
            ("100.127.255.254", IpClass::SharedAddressSpace),
            ("0.0.0.0", IpClass::Unspecified),
            ("0.1.2.3", IpClass::Reserved),
            ("255.255.255.255", IpClass::Broadcast),
            ("224.0.0.1", IpClass::Multicast),
            ("239.255.255.255", IpClass::Multicast),
            ("192.0.2.1", IpClass::Documentation),
            ("198.51.100.1", IpClass::Documentation),
            ("203.0.113.1", IpClass::Documentation),
            ("198.18.0.1", IpClass::Benchmarking),
            ("198.19.255.254", IpClass::Benchmarking),
            ("192.0.0.170", IpClass::ProtocolAssignment),
            ("240.0.0.1", IpClass::Reserved),
            ("255.255.255.254", IpClass::Reserved),
            ("1.1.1.1", IpClass::Public),
            ("93.184.215.14", IpClass::Public),
            ("100.63.255.255", IpClass::Public),
            ("100.128.0.1", IpClass::Public),
            ("172.32.0.1", IpClass::Public),
            ("198.20.0.1", IpClass::Public),
        ] {
            let parsed = ip(addr);
            assert_eq!(classify_ip(parsed), expected, "{addr}");
            assert_eq!(is_public_ip(parsed), expected == IpClass::Public, "{addr}");
        }
    }

    #[test]
    fn classifies_ipv6_ranges_and_unwraps_ipv4_mapped() {
        for (addr, expected) in [
            ("::1", IpClass::Loopback),
            ("::", IpClass::Unspecified),
            ("fc00::1", IpClass::Private),
            ("fd00:ec2::254", IpClass::Private),
            ("fec0::1", IpClass::Private),
            ("fe80::1", IpClass::LinkLocal),
            ("ff02::1", IpClass::Multicast),
            ("2001:db8::1", IpClass::Documentation),
            ("64:ff9b::1.1.1.1", IpClass::Reserved),
            ("::93.184.215.14", IpClass::Reserved),
            // RFC 2765 SIIT IPv4-translated (::ffff:0:0:0/96) and RFC 6666 discard-only (100::/64).
            ("::ffff:0:0:0", IpClass::Reserved),
            ("::ffff:0:127.0.0.1", IpClass::Reserved),
            ("::ffff:0:93.184.215.14", IpClass::Reserved),
            ("100::", IpClass::Reserved),
            ("100::1", IpClass::Reserved),
            ("100::ffff:ffff:ffff:ffff", IpClass::Reserved),
            ("100:0:0:1::1", IpClass::Public),
            ("2606:4700::1111", IpClass::Public),
            // IPv4-mapped IPv6 unwraps directly to IPv4 classification.
            ("::ffff:127.0.0.1", IpClass::Loopback),
            ("::ffff:10.0.0.1", IpClass::Private),
            ("::ffff:169.254.169.254", IpClass::LinkLocal),
            ("::ffff:100.64.0.1", IpClass::SharedAddressSpace),
            ("::ffff:198.18.0.1", IpClass::Benchmarking),
            ("::ffff:203.0.113.1", IpClass::Documentation),
            ("::ffff:240.0.0.1", IpClass::Reserved),
            ("::ffff:93.184.215.14", IpClass::Public),
        ] {
            let parsed = ip(addr);
            assert_eq!(classify_ip(parsed), expected, "{addr}");
            assert_eq!(is_public_ip(parsed), expected == IpClass::Public, "{addr}");
        }
    }

    #[test]
    fn embedded_v4_extracts_transition_addresses() {
        let v6 = |s: &str| s.parse::<Ipv6Addr>().unwrap();
        let v4 = |s: &str| s.parse::<Ipv4Addr>().unwrap();
        assert_eq!(embedded_v4(v6("::ffff:100.64.1.2")), vec![v4("100.64.1.2")]);
        assert_eq!(embedded_v4(v6("::127.0.0.1")), vec![v4("127.0.0.1")]);
        assert_eq!(embedded_v4(v6("::ffff:0:127.0.0.1")), vec![v4("127.0.0.1")]);
        assert_eq!(
            embedded_v4(v6("::ffff:0:169.254.169.254")),
            vec![v4("169.254.169.254")]
        );
        assert_eq!(embedded_v4(v6("64:ff9b::a9fe:a9fe")), vec![v4("169.254.169.254")]);
        assert_eq!(embedded_v4(v6("64:ff9b:1::a00:1")), vec![v4("10.0.0.1")]);
        assert_eq!(embedded_v4(v6("2002:c0a8:0101::1")), vec![v4("192.168.1.1")]);
        assert_eq!(
            embedded_v4(v6("2001:0:4136:e378:8000:63bf:80ff:fffe")),
            vec![v4("65.54.227.120"), v4("127.0.0.1")]
        );
        assert!(embedded_v4(v6("2606:4700::1111")).is_empty());
        assert!(embedded_v4(v6("::1")).is_empty());
        assert!(embedded_v4(v6("::")).is_empty());
    }
}
