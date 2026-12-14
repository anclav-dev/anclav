//! Reading and editing raw IPv4 packets: headers, checksums (recomputed for IPv4,
//! adjusted per RFC 1624 for TCP and UDP so fragments stay right), the MSS option,
//! and the IPv4 header that an ICMP error carries.

use std::net::Ipv4Addr;

pub const TCP: u8 = 6;
pub const UDP: u8 = 17;
pub const ICMP: u8 = 1;
const IPV4_MIN_HEADER: usize = 20;
const TCP_MIN_HEADER: usize = 20;
const UDP_HEADER: usize = 8;
const ICMP_HEADER: usize = 8;
const TCP_SYN: u8 = 0x02;
const TCP_OPTION_MSS: u8 = 2;
const TCP_OPTION_END: u8 = 0;
const TCP_OPTION_NOP: u8 = 1;
const MORE_FRAGMENTS: u16 = 0x2000;
const OFFSET_MASK: u16 = 0x1FFF;
pub const ICMP_ECHO_REPLY: u8 = 0;
pub const ICMP_ECHO_REQUEST: u8 = 8;
/// ICMP errors that quote the packet they are about: unreachable, time exceeded,
/// parameter problem.
pub const ICMP_ERRORS: [u8; 3] = [3, 11, 12];

/// What a packet is, read from its headers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Headers {
    pub proto: u8,
    pub src: Ipv4Addr,
    pub dst: Ipv4Addr,
    /// Ports (or the ICMP echo identifier as both); `None` in later fragments.
    pub ports: Option<(u16, u16)>,
    pub tcp_flags: u8,
    /// The ICMP type, in the first fragment.
    pub icmp_type: Option<u8>,
    /// Part of a fragmented packet (first or later).
    pub fragment: bool,
    pub header_len: usize,
    pub total_len: usize,
}

pub fn be16(b: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([b[at], b[at + 1]])
}

/// `None` for anything that is not a readable IPv4 packet, and — as Linux does — for
/// a first fragment too short to hold its TCP header.
pub fn headers(p: &[u8]) -> Option<Headers> {
    if p.len() < IPV4_MIN_HEADER || p[0] >> 4 != 4 {
        return None;
    }
    let header_len = usize::from(p[0] & 0x0F) * 4;
    let total_len = usize::from(be16(p, 2));
    if header_len < IPV4_MIN_HEADER || total_len < header_len || total_len > p.len() {
        return None;
    }
    let flags = be16(p, 6);
    let first = flags & OFFSET_MASK == 0;
    let fragment = flags & MORE_FRAGMENTS != 0 || !first;
    let proto = p[9];
    let l4 = &p[header_len..total_len];
    if first && proto == TCP && l4.len() < TCP_MIN_HEADER {
        return None;
    }
    let (ports, tcp_flags, icmp_type) = match proto {
        TCP if first => (Some((be16(l4, 0), be16(l4, 2))), l4[13], None),
        UDP if first && l4.len() >= UDP_HEADER => (Some((be16(l4, 0), be16(l4, 2))), 0, None),
        ICMP if first && l4.len() >= ICMP_HEADER => (Some((be16(l4, 4), be16(l4, 4))), 0, Some(l4[0])),
        _ => (None, 0, None),
    };
    Some(Headers {
        proto,
        src: Ipv4Addr::new(p[12], p[13], p[14], p[15]),
        dst: Ipv4Addr::new(p[16], p[17], p[18], p[19]),
        ports,
        tcp_flags,
        icmp_type,
        fragment,
        header_len,
        total_len,
    })
}

/// One's complement sum of 16-bit words.
fn sum(data: &[u8]) -> u32 {
    data.chunks(2)
        .map(|c| u32::from(u16::from_be_bytes([c[0], *c.get(1).unwrap_or(&0)])))
        .sum()
}

fn fold(mut s: u32) -> u16 {
    while s > 0xFFFF {
        s = (s & 0xFFFF) + (s >> 16);
    }
    u16::try_from(s).unwrap_or(0xFFFF)
}

/// `checksum` after `old` became `new` (equal lengths, even).
fn adjust(checksum: u16, old: &[u8], new: &[u8]) -> u16 {
    let removed: u32 = old
        .chunks(2)
        .map(|c| u32::from(!u16::from_be_bytes([c[0], c[1]])))
        .sum();
    !fold(u32::from(!checksum) + removed + sum(new))
}

/// Computes a checksum field from scratch over `data` (the field at `at` zeroed).
fn fill(data: &mut [u8], at: usize) {
    data[at] = 0;
    data[at + 1] = 0;
    let c = !fold(sum(data));
    data[at..at + 2].copy_from_slice(&c.to_be_bytes());
}

pub fn fill_ip_checksum(p: &mut [u8], header_len: usize) {
    fill(&mut p[..header_len], 10);
}

/// Where the L4 checksum is, if this packet carries it and it is in use.
fn l4_checksum_at(p: &[u8], h: &Headers) -> Option<usize> {
    h.ports?;
    let at = match h.proto {
        TCP => h.header_len + 16,
        UDP => h.header_len + 6,
        _ => return None,
    };
    // A UDP checksum of zero means none was computed; it stays so.
    (h.proto == TCP || be16(p, at) != 0).then_some(at)
}

/// Replaces the address at `at` (12: source, 16: destination).
pub fn set_addr(p: &mut [u8], h: &Headers, at: usize, new: Ipv4Addr) {
    let old: [u8; 4] = p[at..at + 4].try_into().unwrap_or_default();
    if old == new.octets() {
        return;
    }
    if let Some(c) = l4_checksum_at(p, h) {
        let mut fixed = adjust(be16(p, c), &old, &new.octets());
        if h.proto == UDP && fixed == 0 {
            fixed = 0xFFFF;
        }
        p[c..c + 2].copy_from_slice(&fixed.to_be_bytes());
    }
    p[at..at + 4].copy_from_slice(&new.octets());
}

fn set_word(p: &mut [u8], h: &Headers, at: usize, new: u16) {
    let old = p[at..at + 2].to_vec();
    if let Some(c) = l4_checksum_at(p, h) {
        let fixed = adjust(be16(p, c), &old, &new.to_be_bytes());
        p[c..c + 2].copy_from_slice(&fixed.to_be_bytes());
    }
    p[at..at + 2].copy_from_slice(&new.to_be_bytes());
}

/// Lowers a SYN's MSS option to what fits the tunnel.
pub fn clamp_mss(p: &mut [u8], h: &Headers, max: u16) {
    if h.proto != TCP || h.tcp_flags & TCP_SYN == 0 || h.ports.is_none() {
        return;
    }
    let tcp = h.header_len;
    let data_offset = usize::from(p[tcp + 12] >> 4) * 4;
    let mut i = tcp + TCP_MIN_HEADER;
    let end = (tcp + data_offset).min(h.total_len);
    while i < end {
        match p[i] {
            TCP_OPTION_END => return,
            TCP_OPTION_NOP => i += 1,
            kind => {
                let len = usize::from(*p.get(i + 1).unwrap_or(&0));
                if len < 2 || i + len > end {
                    return;
                }
                if kind == TCP_OPTION_MSS && len == 4 && be16(p, i + 2) > max {
                    set_word(p, h, i + 2, max);
                }
                i += len;
            }
        }
    }
}

/// The packet an ICMP error quotes, as headers, if there is one.
pub fn quoted(p: &[u8], h: &Headers) -> Option<Headers> {
    if !h.icmp_type.is_some_and(|t| ICMP_ERRORS.contains(&t)) {
        return None;
    }
    let inner = &p[h.header_len + ICMP_HEADER..h.total_len];
    // The quote is cut short on purpose (header plus 8 bytes): read what is there.
    let len = usize::from(*inner.first()? & 0x0F) * 4;
    if inner.len() < len + 4 || len < IPV4_MIN_HEADER {
        return None;
    }
    let ports = Some((be16(inner, len), be16(inner, len + 2)));
    Some(Headers {
        proto: inner[9],
        src: Ipv4Addr::new(inner[12], inner[13], inner[14], inner[15]),
        dst: Ipv4Addr::new(inner[16], inner[17], inner[18], inner[19]),
        ports,
        tcp_flags: 0,
        icmp_type: None,
        fragment: false,
        header_len: len,
        total_len: inner.len(),
    })
}

/// Rewrites the addresses of the packet an ICMP error quotes (`src`, `dst` where
/// given), then that header's checksum and the ICMP checksum.
pub fn rewrite_quoted(p: &mut [u8], h: &Headers, src: Option<Ipv4Addr>, dst: Option<Ipv4Addr>) {
    let icmp = h.header_len;
    let inner = icmp + ICMP_HEADER;
    let inner_len = usize::from(p[inner] & 0x0F) * 4;
    if let Some(a) = src {
        p[inner + 12..inner + 16].copy_from_slice(&a.octets());
    }
    if let Some(a) = dst {
        p[inner + 16..inner + 20].copy_from_slice(&a.octets());
    }
    fill(&mut p[inner..inner + inner_len], 10);
    fill(&mut p[icmp..h.total_len], 2);
}
