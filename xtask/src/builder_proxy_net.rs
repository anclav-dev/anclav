//! Target parsing, SSRF address filtering, and upstream TCP connection for the
//! builder HTTP/CONNECT proxy (pure `std`).

use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const IO_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Policy {
    PublicOnly,
    #[cfg(test)]
    AllowAll,
}

#[derive(Debug)]
pub(super) enum ConnectError {
    Blocked,
    Timeout,
    Failed(String),
}

pub(super) fn split_http_url(url: &str) -> Option<(&str, String)> {
    let prefix = url.get(..7)?;
    if !prefix.eq_ignore_ascii_case("http://") {
        return None;
    }
    let after = &url[7..];
    let (authority, path) = match after.find(['/', '?']) {
        Some(i) if after.as_bytes()[i] == b'/' => (&after[..i], after[i..].to_owned()),
        Some(i) => (&after[..i], format!("/{}", &after[i..])),
        None => (after, "/".to_owned()),
    };
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    Some((authority, path))
}

pub(super) fn parse_host_port(authority: &str, default_port: u16) -> Option<(String, u16)> {
    let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
        let (h, tail) = rest.split_once(']')?;
        let p = if tail.is_empty() {
            default_port
        } else {
            tail.strip_prefix(':')?.parse::<u16>().ok()?
        };
        (h, p)
    } else if let Some((h, p_str)) = authority.rsplit_once(':') {
        if h.contains(':') {
            return None;
        }
        (h, p_str.parse::<u16>().ok()?)
    } else {
        (authority, default_port)
    };
    if host.is_empty() || port == 0 || host.bytes().any(|b| b.is_ascii_control() || b == b' ') {
        return None;
    }
    Some((host.to_ascii_lowercase(), port))
}

fn is_blocked_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_multicast()
        || ip.is_broadcast()
        || ip.is_unspecified()
        || a == 0
        || (a == 100 && (b & 0xC0) == 64)
        || (a == 192 && b == 0 && c == 0)
        || (a == 198 && (b & 0xFE) == 18)
        || a >= 240
}

fn is_blocked_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_blocked_v4(v4);
    }
    let s = ip.segments();
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (s[0] & 0xFE00) == 0xFC00 // ULA fc00::/7
        || (s[0] & 0xFFC0) == 0xFE80 // link-local fe80::/10
        || (s[0] & 0xFFC0) == 0xFEC0 // deprecated site-local fec0::/10
        || s[0] == 0x0064 // NAT64 64:ff9b::/96 and 64:ff9b:1::/48
        || s[..6] == [0; 6] // IPv4-compatible ::/96
        || (s[..4] == [0; 4] && s[4] == 0xFFFF && s[5] == 0) // IPv4-translated ::ffff:0:0:0/96
        || s[0] == 0x2002 // 6to4 2002::/16
        || (s[0] == 0x2001 && s[1] == 0) // Teredo 2001::/32
        || (s[0] == 0x2001 && s[1] == 0x0DB8) // documentation 2001:db8::/32
        || (s[0] == 0x0100 && s[1] == 0 && s[2] == 0 && s[3] == 0) // discard 100::/64
}

pub(super) fn is_blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_blocked_v4(v4),
        IpAddr::V6(v6) => is_blocked_v6(v6),
    }
}

fn is_blocked_hostname(host: &str) -> bool {
    let trimmed = host.trim_end_matches('.');
    trimmed.eq_ignore_ascii_case("localhost")
        || trimmed.rsplit_once('.').is_some_and(|(_, tld)| {
            tld.eq_ignore_ascii_case("localhost") || tld.eq_ignore_ascii_case("local")
        })
}

fn resolve_addrs(host: &str, port: u16, policy: Policy) -> Result<Vec<SocketAddr>, ConnectError> {
    if policy == Policy::PublicOnly && is_blocked_hostname(host) {
        return Err(ConnectError::Blocked);
    }
    let mut addrs: Vec<SocketAddr> = match host.parse::<IpAddr>() {
        Ok(ip) => vec![SocketAddr::new(ip, port)],
        Err(_) => (host, port)
            .to_socket_addrs()
            .map_err(|e| ConnectError::Failed(e.to_string()))?
            .collect(),
    };
    if addrs.is_empty() {
        return Err(ConnectError::Failed("no addresses resolved".into()));
    }
    if policy == Policy::PublicOnly && addrs.iter().any(|a| is_blocked_ip(a.ip())) {
        return Err(ConnectError::Blocked);
    }
    addrs.sort_by_key(|a| u8::from(!a.is_ipv4()));
    Ok(addrs)
}

pub(super) fn connect_upstream(host: &str, port: u16, policy: Policy) -> Result<TcpStream, ConnectError> {
    let addrs = resolve_addrs(host, port, policy)?;
    let mut last_err = ConnectError::Failed("no address".into());
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) {
            Ok(stream) => {
                let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
                let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
                let _ = stream.set_nodelay(true);
                return Ok(stream);
            }
            Err(err) if err.kind() == ErrorKind::TimedOut => {
                last_err = ConnectError::Timeout;
            }
            Err(err) => {
                last_err = ConnectError::Failed(err.to_string());
            }
        }
    }
    Err(last_err)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests fail on purpose")]

    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

    use super::{is_blocked_ip, parse_host_port, split_http_url};

    #[test]
    fn blocks_non_public_v4_and_v6_addresses() {
        let blocked: &[IpAddr] = &[
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            IpAddr::V4(Ipv4Addr::new(127, 255, 255, 254)),
            IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)),
            IpAddr::V4(Ipv4Addr::new(172, 16, 0, 1)),
            IpAddr::V4(Ipv4Addr::new(172, 31, 255, 254)),
            IpAddr::V4(Ipv4Addr::new(192, 168, 1, 1)),
            IpAddr::V4(Ipv4Addr::new(169, 254, 169, 254)),
            IpAddr::V4(Ipv4Addr::new(100, 64, 0, 1)),
            IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            IpAddr::V6(Ipv6Addr::LOCALHOST),
            IpAddr::V6("fc00::1".parse().unwrap()),
            IpAddr::V6("fd12:3456::1".parse().unwrap()),
            IpAddr::V6("fe80::1".parse().unwrap()),
            IpAddr::V6("fec0::1".parse().unwrap()),
            IpAddr::V6("64:ff9b::1".parse().unwrap()),
            IpAddr::V6("64:ff9b:1::1".parse().unwrap()),
            IpAddr::V6("::127.0.0.1".parse().unwrap()),
            IpAddr::V6("::ffff:0:127.0.0.1".parse().unwrap()),
            IpAddr::V6("2002:7f00:1::1".parse().unwrap()),
            IpAddr::V6("2001::1".parse().unwrap()),
            IpAddr::V6("2001:db8::1".parse().unwrap()),
            IpAddr::V6("100::1".parse().unwrap()),
            IpAddr::V6("::ffff:127.0.0.1".parse().unwrap()),
            IpAddr::V6("::ffff:10.0.0.1".parse().unwrap()),
            IpAddr::V6("::ffff:169.254.169.254".parse().unwrap()),
        ];
        for ip in blocked {
            assert!(is_blocked_ip(*ip), "expected {ip} to be blocked");
        }
        let public: &[IpAddr] = &[
            IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)),
            IpAddr::V4(Ipv4Addr::new(151, 101, 1, 140)),
            IpAddr::V6("2606:4700:4700::1111".parse().unwrap()),
        ];
        for ip in public {
            assert!(!is_blocked_ip(*ip), "expected {ip} to be allowed");
        }
    }

    #[test]
    fn parses_host_port_and_http_urls() {
        assert_eq!(
            parse_host_port("deb.debian.org:80", 80),
            Some(("deb.debian.org".into(), 80))
        );
        assert_eq!(
            parse_host_port("[2606:4700::1]:443", 443),
            Some(("2606:4700::1".into(), 443))
        );
        assert_eq!(parse_host_port("bad:0", 80), None);
        assert_eq!(
            split_http_url("http://deb.debian.org/debian/dists/trixie"),
            Some(("deb.debian.org", "/debian/dists/trixie".into()))
        );
        assert_eq!(split_http_url("https://deb.debian.org/"), None);
    }
}
