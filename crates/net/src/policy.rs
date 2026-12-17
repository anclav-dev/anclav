//! What the guest may never reach, whatever the exit: the host itself, its local
//! networks, cloud metadata, and names that only make sense on a local network.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use anclav_domain::{IpClass, classify_v4, classify_v6};

/// Why a destination is refused. Shown in the connection log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Loopback,
    PrivateNetwork,
    LinkLocal,
    SharedAddressSpace,
    Multicast,
    Reserved,
    UnknownFakeAddress,
    LocalName,
    BadName,
    NumericName,
    HostNetwork,
    OnionRequiresTor,
}

impl Refusal {
    /// The stable code the app words (`crate::Why::code`).
    pub fn code(self) -> &'static str {
        match self {
            Self::Loopback => "loopback",
            Self::PrivateNetwork => "privateNetwork",
            Self::LinkLocal => "linkLocal",
            Self::SharedAddressSpace => "sharedAddressSpace",
            Self::Multicast => "multicast",
            Self::Reserved => "reserved",
            Self::UnknownFakeAddress => "unknownFakeAddress",
            Self::LocalName => "localName",
            Self::BadName => "badName",
            Self::NumericName => "numericName",
            Self::HostNetwork => "hostNetwork",
            Self::OnionRequiresTor => "onionRequiresTor",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Loopback => "loopback address",
            Self::PrivateNetwork => "private network address",
            Self::LinkLocal => "link-local address",
            Self::SharedAddressSpace => "shared address space (CGNAT)",
            Self::Multicast => "multicast or broadcast address",
            Self::Reserved => "reserved address",
            Self::UnknownFakeAddress => "address the resolver never handed out",
            Self::LocalName => "local network name",
            Self::BadName => "malformed name",
            Self::NumericName => "name ending in a number (an address in disguise)",
            Self::HostNetwork => "the host's own network",
            Self::OnionRequiresTor => ".onion addresses require a Tor exit",
        }
    }
}

/// `None` when the guest may connect to `ip`.
pub fn check_v4(ip: Ipv4Addr) -> Option<Refusal> {
    match classify_v4(ip) {
        IpClass::Public | IpClass::Documentation => None,
        IpClass::Loopback => Some(Refusal::Loopback),
        IpClass::Private => Some(Refusal::PrivateNetwork),
        IpClass::LinkLocal => Some(Refusal::LinkLocal),
        IpClass::SharedAddressSpace => Some(Refusal::SharedAddressSpace),
        IpClass::Multicast | IpClass::Broadcast => Some(Refusal::Multicast),
        IpClass::Unspecified | IpClass::Benchmarking | IpClass::ProtocolAssignment | IpClass::Reserved => {
            Some(Refusal::Reserved)
        }
    }
}

/// Addresses the system exit resolved on the host: the same rules, so a public name
/// that points at the host or its network (DNS rebinding) is refused too.
pub fn check_ip(ip: IpAddr) -> Option<Refusal> {
    match ip {
        IpAddr::V4(v4) => check_v4(v4),
        IpAddr::V6(v6) => check_v6(v6),
    }
}

/// `None` when the guest may connect to `ip`. An IPv6 address that carries an IPv4
/// one (mapped, compatible, NAT64, 6to4, Teredo) is judged by that one too, since
/// it reaches it.
pub fn check_v6(ip: Ipv6Addr) -> Option<Refusal> {
    if let Some(why) = embedded_v4(ip).into_iter().find_map(check_v4) {
        return Some(why);
    }
    if ip.to_ipv4_mapped().is_some() {
        return None;
    }
    match classify_v6(ip) {
        IpClass::Public => None,
        IpClass::Loopback => Some(Refusal::Loopback),
        IpClass::Private => Some(Refusal::PrivateNetwork),
        IpClass::LinkLocal => Some(Refusal::LinkLocal),
        IpClass::SharedAddressSpace => Some(Refusal::SharedAddressSpace),
        IpClass::Multicast | IpClass::Broadcast => Some(Refusal::Multicast),
        IpClass::Unspecified
        | IpClass::Documentation
        | IpClass::Benchmarking
        | IpClass::ProtocolAssignment
        | IpClass::Reserved => Some(Refusal::Reserved),
    }
}

/// The IPv4 addresses an IPv6 address leads to: the one mapped (`::ffff:a.b.c.d`)
/// or carried (`::a.b.c.d`, NAT64 `64:ff9b::/96` and `64:ff9b:1::/48`), a 6to4
/// router's (`2002:a.b.c.d::/48`), and a Teredo server's and client's (`2001::/32`,
/// the client's inverted).
pub fn embedded_v4(ip: Ipv6Addr) -> Vec<Ipv4Addr> {
    anclav_domain::embedded_v4(ip)
}

/// Suffixes that name machines on a local network rather than on the internet.
const LOCAL_SUFFIXES: [&str; 8] = [
    "local",
    "lan",
    "home",
    "internal",
    "localhost",
    "localdomain",
    "home.arpa",
    "intranet",
];
const NAME_MAX: usize = 253;
const LABEL_MAX: usize = 63;
/// Exact base32 label length of a Tor v3 onion service address (56 chars).
const ONION_V3_LABEL_LEN: usize = 56;

/// True when `name` is in the `.onion` namespace (case-insensitive, trailing dot ignored).
pub fn is_onion_name(name: &str) -> bool {
    let trimmed = name.trim_end_matches('.');
    trimmed.eq_ignore_ascii_case("onion")
        || trimmed
            .rsplit_once('.')
            .is_some_and(|(_, tld)| tld.eq_ignore_ascii_case("onion"))
}

/// True when `name` is a valid lowercase Tor v3 `.onion` hostname (56-char RFC 4648
/// base32 address plus optional subdomains).
pub fn is_valid_onion_v3(name: &str) -> bool {
    if !(1..=NAME_MAX).contains(&name.len()) {
        return false;
    }
    let labels: Vec<&str> = name.split('.').collect();
    if labels.len() < 2 {
        return false;
    }
    let Some((tld, rest)) = labels.split_last() else {
        return false;
    };
    if *tld != "onion" {
        return false;
    }
    let Some((onion, subdomains)) = rest.split_last() else {
        return false;
    };
    if onion.len() != ONION_V3_LABEL_LEN || !onion.bytes().all(|b| matches!(b, b'a'..=b'z' | b'2'..=b'7')) {
        return false;
    }
    subdomains.iter().all(|label| {
        (1..=LABEL_MAX).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
    })
}

/// `None` when the guest may look up and reach `name` (lowercase, no trailing dot)
/// on a non-Tor exit (`.onion` addresses are always refused fail-closed here).
#[cfg(test)]
pub fn check_name(name: &str) -> Option<Refusal> {
    check_name_for_exit(name, false)
}

/// `None` when the guest may look up and reach `name` (lowercase, no trailing dot).
/// When `allow_onion` is true (Tor exit), valid v3 `.onion` addresses and their
/// subdomains are accepted; on non-Tor exits any `.onion` name is refused fail-closed.
pub fn check_name_for_exit(name: &str, allow_onion: bool) -> Option<Refusal> {
    if is_onion_name(name) {
        if !allow_onion {
            return Some(Refusal::OnionRequiresTor);
        }
        return (!is_valid_onion_v3(name)).then_some(Refusal::BadName);
    }
    let well_formed = (1..=NAME_MAX).contains(&name.len())
        && name.split('.').all(|label| {
            (1..=LABEL_MAX).contains(&label.len())
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
        });
    if !well_formed {
        return Some(Refusal::BadName);
    }
    // No top-level domain is numeric; such a name is an address ("127.0.0.1" asked as
    // a name) and could reach anything a resolver makes of it.
    if name
        .rsplit('.')
        .next()
        .is_some_and(|tld| tld.bytes().all(|b| b.is_ascii_digit()))
    {
        return Some(Refusal::NumericName);
    }
    // A single label is completed with the host's search domains by most resolvers.
    let single_label = !name.contains('.');
    let local = LOCAL_SUFFIXES
        .iter()
        .any(|s| name == *s || name.strip_suffix(s).is_some_and(|rest| rest.ends_with('.')));
    (single_label || local).then_some(Refusal::LocalName)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v4(s: &str) -> Ipv4Addr {
        s.parse().unwrap()
    }

    #[test]
    fn the_host_its_networks_and_metadata_are_refused() {
        for (ip, why) in [
            ("127.0.0.1", Refusal::Loopback),
            ("10.0.2.2", Refusal::PrivateNetwork),
            ("172.16.5.4", Refusal::PrivateNetwork),
            ("192.168.1.1", Refusal::PrivateNetwork),
            ("169.254.169.254", Refusal::LinkLocal),
            ("100.100.100.100", Refusal::SharedAddressSpace),
            ("224.0.0.251", Refusal::Multicast),
            ("255.255.255.255", Refusal::Multicast),
            ("0.1.2.3", Refusal::Reserved),
            ("240.0.0.1", Refusal::Reserved),
            ("198.19.0.1", Refusal::Reserved),
            ("192.0.0.170", Refusal::Reserved),
        ] {
            assert_eq!(check_v4(v4(ip)), Some(why), "{ip}");
        }
    }

    #[test]
    fn public_addresses_pass() {
        for ip in [
            "1.1.1.1",
            "93.184.215.14",
            "100.128.0.1",
            "172.32.0.1",
            "198.20.0.1",
        ] {
            assert_eq!(check_v4(v4(ip)), None, "{ip}");
        }
        assert_eq!(check_ip("2606:4700::1111".parse().unwrap()), None);
    }

    #[test]
    fn ipv6_forms_of_local_addresses_are_refused() {
        for ip in [
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:192.168.1.1",
            "ff02::fb",
            "64:ff9b::a00:1",
        ] {
            assert!(check_ip(ip.parse().unwrap()).is_some(), "{ip}");
        }
    }

    #[test]
    fn ipv6_forms_that_carry_a_refused_ipv4_address_are_refused_for_it() {
        for (ip, why) in [
            ("::ffff:127.0.0.1", Refusal::Loopback),
            ("::127.0.0.1", Refusal::Loopback),
            ("::169.254.169.254", Refusal::LinkLocal),
            ("64:ff9b::a9fe:a9fe", Refusal::LinkLocal),
            ("64:ff9b:1::a00:1", Refusal::PrivateNetwork),
            ("2002:c0a8:0101::1", Refusal::PrivateNetwork),
            ("2002:7f00:1::1", Refusal::Loopback),
            // Teredo: server 65.54.227.120, client 127.0.0.1 (inverted 80ff:fffe).
            ("2001:0:4136:e378:8000:63bf:80ff:fffe", Refusal::Loopback),
            // Teredo with a private server.
            ("2001:0:c0a8:101::1", Refusal::PrivateNetwork),
            ("fd00:ec2::254", Refusal::PrivateNetwork),
            ("fec0::1", Refusal::PrivateNetwork),
        ] {
            assert_eq!(check_ip(ip.parse().unwrap()), Some(why), "{ip}");
        }
        // The forms with a public IPv4 address inside: 6to4 and Teredo reach it;
        // NAT64 and the compatible form stay refused (a gateway of the host's).
        assert_eq!(check_ip("2002:5db8:d70e::1".parse().unwrap()), None);
        assert_eq!(
            check_ip("64:ff9b::5db8:d70e".parse().unwrap()),
            Some(Refusal::Reserved)
        );
        assert_eq!(
            check_ip("::93.184.215.14".parse().unwrap()),
            Some(Refusal::Reserved)
        );
        assert_eq!(check_ip("::ffff:93.184.215.14".parse().unwrap()), None);
    }

    #[test]
    fn local_and_malformed_names_are_refused() {
        for name in [
            "printer.local",
            "nas.lan",
            "router.home",
            "db.internal",
            "localhost",
            "x.home.arpa",
            "intranet",
        ] {
            assert_eq!(check_name(name), Some(Refusal::LocalName), "{name}");
        }
        for name in [
            "",
            "a..b",
            "bad name.com",
            "UPPER.com",
            &format!("{}.com", "a".repeat(64)),
        ] {
            assert_eq!(check_name(name), Some(Refusal::BadName), "{name}");
        }
        for name in ["127.0.0.1", "10.0.0.1", "x.123"] {
            assert_eq!(check_name(name), Some(Refusal::NumericName), "{name}");
        }
        for name in [
            "1.example",
            "example.com",
            "github.com",
            "my-home.example",
            "_dmarc.example.org",
        ] {
            assert_eq!(check_name(name), None, "{name}");
        }
    }

    #[test]
    fn onion_v3_names_are_allowed_only_on_tor_exits() {
        let v3 = "duckduckgogg42xjoc72x3sjasowoarfbgcmvfimaftt6twagswzczad.onion";
        let sub = format!("www.{v3}");
        assert_eq!(check_name(v3), Some(Refusal::OnionRequiresTor));
        assert_eq!(check_name(&sub), Some(Refusal::OnionRequiresTor));
        assert_eq!(check_name("foo.onion"), Some(Refusal::OnionRequiresTor));
        assert_eq!(check_name_for_exit(v3, true), None);
        assert_eq!(check_name_for_exit(&sub, true), None);
        assert_eq!(
            check_name_for_exit("3g2upl4pq6kufc4m.onion", true),
            Some(Refusal::BadName)
        );
        assert_eq!(check_name_for_exit("foo.onion", true), Some(Refusal::BadName));
    }
}
