//! Minimal DNS wire client for resolving an exit proxy's hostname over UDP/53
//! *inside* a WireGuard entry tunnel (zero host DNS leak), and the `A`/`AAAA`
//! messages a guest's name is looked up with through a far end (ADR 0035).

use std::net::{Ipv4Addr, Ipv6Addr};
use std::time::{Duration, Instant as StdInstant};

use smoltcp::iface::{SocketHandle, SocketSet};
use smoltcp::socket::udp;
use smoltcp::wire::{IpAddress, IpEndpoint};
use tokio::sync::oneshot;

use crate::exit::{ExitError, Upstream};
use crate::why::Why;

const DNS_PORT: u16 = 53;
const DNS_RETRY: Duration = Duration::from_secs(2);
const DNS_TIMEOUT: Duration = Duration::from_secs(8);
const DNS_QUEUE: usize = 8;
const DNS_BUFFER: usize = 4 * 1024;

const HEADER_LEN: usize = 12;
pub(crate) const TYPE_A: u16 = 1;
pub(crate) const TYPE_AAAA: u16 = 28;
const CLASS_IN: u16 = 1;
const FLAG_RD: u8 = 0x01;
const FLAG_QR: u8 = 0x80;
const LABEL_MAX: usize = 63;
const WIRE_NAME_MAX: usize = 255;
const COMPRESSION_MASK: u8 = 0xC0;
/// Cap compression pointer jumps so a malformed answer cannot loop.
const MAX_JUMPS: usize = 16;

/// Builds a standard recursive IPv4 `A` query for `name` with transaction `id`.
/// Returns `None` if `name` is empty or has a label over 63 bytes.
pub(crate) fn encode_a_query(id: u16, name: &str) -> Option<Vec<u8>> {
    encode_query(id, name, TYPE_A)
}

/// The same for records of `qtype` (`TYPE_A`, `TYPE_AAAA`).
pub(crate) fn encode_query(id: u16, name: &str, qtype: u16) -> Option<Vec<u8>> {
    let trimmed = name.trim_end_matches('.');
    if trimmed.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(HEADER_LEN + trimmed.len() + 6);
    out.extend_from_slice(&id.to_be_bytes());
    out.extend_from_slice(&[FLAG_RD, 0x00]); // RD=1
    out.extend_from_slice(&1u16.to_be_bytes()); // QDCOUNT=1
    out.extend_from_slice(&[0; 6]); // ANCOUNT=0, NSCOUNT=0, ARCOUNT=0
    for label in trimmed.split('.') {
        if label.is_empty() || label.len() > LABEL_MAX {
            return None;
        }
        out.push(u8::try_from(label.len()).ok()?);
        out.extend_from_slice(label.as_bytes());
    }
    out.push(0);
    if out.len() - HEADER_LEN > WIRE_NAME_MAX {
        return None;
    }
    out.extend_from_slice(&qtype.to_be_bytes());
    out.extend_from_slice(&CLASS_IN.to_be_bytes());
    Some(out)
}

/// Decodes a DNS domain name starting at `offset`, returning `(dot-joined name, next index)`.
fn read_name(msg: &[u8], mut offset: usize) -> Option<(String, usize)> {
    let mut out = String::new();
    let mut wire_len = 0usize;
    let mut jumped = false;
    let mut next_after_jump = 0;
    let mut hops = 0;
    loop {
        let len = *msg.get(offset)?;
        if len == 0 {
            if wire_len + 1 > WIRE_NAME_MAX {
                return None;
            }
            return Some((out, if jumped { next_after_jump } else { offset + 1 }));
        }
        if len & COMPRESSION_MASK == COMPRESSION_MASK {
            let lo = *msg.get(offset + 1)?;
            let ptr = usize::from(u16::from_be_bytes([len & !COMPRESSION_MASK, lo]));
            if !jumped {
                next_after_jump = offset + 2;
                jumped = true;
            }
            hops += 1;
            if hops > MAX_JUMPS || ptr >= msg.len() {
                return None;
            }
            offset = ptr;
        } else if len & COMPRESSION_MASK == 0 {
            let n = usize::from(len);
            let start = offset.checked_add(1)?;
            let end = start.checked_add(n)?;
            let label = std::str::from_utf8(msg.get(start..end)?).ok()?;
            wire_len = wire_len.checked_add(1 + n)?;
            if wire_len >= WIRE_NAME_MAX {
                return None;
            }
            if !out.is_empty() {
                out.push('.');
            }
            out.push_str(label);
            offset = end;
        } else {
            return None;
        }
    }
}

/// Skips a DNS domain name starting at `offset`, returning the next byte index.
fn skip_name(msg: &[u8], mut offset: usize) -> Option<usize> {
    let mut jumped = false;
    let mut next_after_jump = 0;
    let mut hops = 0;
    loop {
        let len = *msg.get(offset)?;
        if len == 0 {
            return Some(if jumped { next_after_jump } else { offset + 1 });
        }
        if len & COMPRESSION_MASK == COMPRESSION_MASK {
            let lo = *msg.get(offset + 1)?;
            let ptr = usize::from(u16::from_be_bytes([len & !COMPRESSION_MASK, lo]));
            if !jumped {
                next_after_jump = offset + 2;
                jumped = true;
            }
            hops += 1;
            if hops > MAX_JUMPS || ptr >= msg.len() {
                return None;
            }
            offset = ptr;
        } else if len & COMPRESSION_MASK == 0 {
            offset = offset.checked_add(1 + usize::from(len))?;
            if offset > msg.len() {
                return None;
            }
        } else {
            return None;
        }
    }
}

/// Extracts the first IPv4 `A` record from a DNS response matching `expected_id`
/// and whose question section matches `expected_name` (`IN A`).
pub(crate) fn parse_a_response(msg: &[u8], expected_id: u16, expected_name: &str) -> Option<Ipv4Addr> {
    parse_a_answers(msg, expected_id, expected_name)?.first().copied()
}

/// Every IPv4 `A` record of a DNS response matching `expected_id` and whose
/// question section matches `expected_name` (`IN A`); `None` for a malformed or
/// unrelated response, empty when the name has no IPv4 address.
pub(crate) fn parse_a_answers(msg: &[u8], expected_id: u16, expected_name: &str) -> Option<Vec<Ipv4Addr>> {
    let found = answers(msg, expected_id, expected_name, TYPE_A)?;
    Some(
        found
            .into_iter()
            .filter_map(|r| <[u8; 4]>::try_from(r).ok().map(Ipv4Addr::from))
            .collect(),
    )
}

/// The same for IPv6 `AAAA` records (`IN AAAA`).
pub(crate) fn parse_aaaa_answers(msg: &[u8], expected_id: u16, expected_name: &str) -> Option<Vec<Ipv6Addr>> {
    let found = answers(msg, expected_id, expected_name, TYPE_AAAA)?;
    Some(
        found
            .into_iter()
            .filter_map(|r| <[u8; 16]>::try_from(r).ok().map(Ipv6Addr::from))
            .collect(),
    )
}

/// The data of every `IN` record of type `kind` in a response to the question
/// `expected_name` (`IN kind`) with transaction `expected_id`.
fn answers<'m>(msg: &'m [u8], expected_id: u16, expected_name: &str, kind: u16) -> Option<Vec<&'m [u8]>> {
    if msg.len() < HEADER_LEN {
        return None;
    }
    if u16::from_be_bytes([msg[0], msg[1]]) != expected_id {
        return None;
    }
    if msg[2] & FLAG_QR == 0 {
        return None;
    }
    let rcode = msg[3] & 0x0F;
    if rcode != 0 {
        return None;
    }
    let qdcount = u16::from_be_bytes([msg[4], msg[5]]);
    let ancount = u16::from_be_bytes([msg[6], msg[7]]);
    if qdcount != 1 {
        return None;
    }
    let want = expected_name.trim_end_matches('.');
    let (qname, mut pos) = read_name(msg, HEADER_LEN)?;
    if !qname.eq_ignore_ascii_case(want) {
        return None;
    }
    let qtail = msg.get(pos..pos + 4)?;
    let qtype = u16::from_be_bytes([qtail[0], qtail[1]]);
    let qclass = u16::from_be_bytes([qtail[2], qtail[3]]);
    if qtype != kind || qclass != CLASS_IN {
        return None;
    }
    pos += 4;
    let mut found = Vec::new();
    for _ in 0..ancount {
        pos = skip_name(msg, pos)?;
        let fixed = msg.get(pos..pos + 10)?;
        let rtype = u16::from_be_bytes([fixed[0], fixed[1]]);
        let rclass = u16::from_be_bytes([fixed[2], fixed[3]]);
        let rdlength = usize::from(u16::from_be_bytes([fixed[8], fixed[9]]));
        pos += 10;
        let rdata = msg.get(pos..pos + rdlength)?;
        pos += rdlength;
        if rtype == kind && rclass == CLASS_IN {
            found.push(rdata);
        }
    }
    Some(found)
}

pub(super) type ConnectReply = oneshot::Sender<Result<Upstream, ExitError>>;

pub(super) struct DnsAsk<'a> {
    pub(super) dns_server: Ipv4Addr,
    pub(super) local_port: u16,
    pub(super) tx_id: u16,
    pub(super) name: &'a str,
    pub(super) port: u16,
    /// A guest's destination: the answer is checked before it is connected to.
    pub(super) guest: bool,
    pub(super) reply: ConnectReply,
    pub(super) now: StdInstant,
}

/// An in-flight DNS A query routed over UDP/53 inside the entry WireGuard tunnel.
pub(super) struct DnsLookup {
    socket: SocketHandle,
    tx_id: u16,
    name: String,
    query: Vec<u8>,
    port: (u16, bool),
    reply: ConnectReply,
    sent_at: StdInstant,
    deadline: StdInstant,
}

impl DnsLookup {
    pub(super) fn start(sockets: &mut SocketSet<'static>, ask: DnsAsk<'_>) -> Option<Self> {
        let Some(query) = encode_a_query(ask.tx_id, ask.name) else {
            let _ = ask.reply.send(Err(ExitError::Down {
                why: Why::ProxyUnreachable,
                detail: Some("bad exit proxy host name".into()),
            }));
            return None;
        };
        let buf =
            || udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; DNS_QUEUE], vec![0u8; DNS_BUFFER]);
        let mut sock = udp::Socket::new(buf(), buf());
        if sock.bind(ask.local_port).is_err() {
            let _ = ask.reply.send(Err(ExitError::entry_down(Why::EntryTunnelDown)));
            return None;
        }
        let _ = sock.send_slice(&query, IpEndpoint::new(IpAddress::Ipv4(ask.dns_server), DNS_PORT));
        let socket = sockets.add(sock);
        Some(Self {
            socket,
            tx_id: ask.tx_id,
            name: ask.name.trim_end_matches('.').to_owned(),
            query,
            port: (ask.port, ask.guest),
            reply: ask.reply,
            sent_at: ask.now,
            deadline: ask.now + DNS_TIMEOUT,
        })
    }
}

/// Advances all in-flight DNS lookups, returning resolved `(ip, (port, guest), reply)` triples.
pub(super) fn poll_lookups(
    lookups: &mut Vec<DnsLookup>,
    sockets: &mut SocketSet<'static>,
    dns_server: Ipv4Addr,
    down: Option<&str>,
    now: StdInstant,
) -> Vec<(Ipv4Addr, (u16, bool), ConnectReply)> {
    let mut resolved = Vec::new();
    let mut kept = Vec::new();
    for mut q in lookups.drain(..) {
        if let Some(text) = down {
            sockets.remove(q.socket);
            let _ = q.reply.send(Err(ExitError::EntryDown {
                why: Why::EntryTunnelDown,
                detail: Some(text.to_owned()),
            }));
            continue;
        }
        let expected_ep = IpEndpoint::new(IpAddress::Ipv4(dns_server), DNS_PORT);
        let mut found = None;
        {
            let sock = sockets.get_mut::<udp::Socket>(q.socket);
            while let Ok((data, meta)) = sock.recv() {
                if meta.endpoint != expected_ep {
                    continue;
                }
                if let Some(ip) = parse_a_response(data, q.tx_id, &q.name) {
                    found = Some(ip);
                    break;
                }
            }
            if found.is_none() && now.duration_since(q.sent_at) >= DNS_RETRY {
                let _ = sock.send_slice(&q.query, expected_ep);
                q.sent_at = now;
            }
        }
        if let Some(ip) = found {
            sockets.remove(q.socket);
            resolved.push((ip, q.port, q.reply));
        } else if now >= q.deadline {
            sockets.remove(q.socket);
            let _ = q.reply.send(Err(ExitError::EntryDown {
                why: Why::EntryTunnelDown,
                detail: Some("DNS lookup inside tunnel timed out".into()),
            }));
        } else {
            kept.push(q);
        }
    }
    *lookups = kept;
    resolved
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_query_and_parses_compressed_a_record() {
        let q = encode_a_query(0x1234, "proxy.example.com").unwrap();
        assert_eq!(&q[0..2], &[0x12, 0x34]);
        // Build a matching reply with a CNAME followed by an A record.
        let mut resp = q.clone();
        resp[2] = 0x81; // QR=1, RD=1
        resp[3] = 0x80; // RA=1, RCODE=0
        resp[6..8].copy_from_slice(&2u16.to_be_bytes()); // ANCOUNT=2
        // Answer 1: CNAME (type 5) pointing to itself (4 bytes rdata)
        resp.extend_from_slice(&[0xC0, 0x0C, 0, 5, 0, 1, 0, 0, 0, 60, 0, 2, 0xC0, 0x0C]);
        // Answer 2: A record 203.0.113.42
        resp.extend_from_slice(&[0xC0, 0x0C, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 203, 0, 113, 42]);
        crate::fixtures_out::save("dns-response.bin", &resp);
        assert_eq!(
            parse_a_response(&resp, 0x1234, "proxy.example.com"),
            Some(Ipv4Addr::new(203, 0, 113, 42))
        );
        assert_eq!(
            parse_a_response(&resp, 0x1234, "PROXY.EXAMPLE.COM."),
            Some(Ipv4Addr::new(203, 0, 113, 42))
        );
        assert_eq!(parse_a_response(&resp, 0x1234, "evil.example.com"), None);
        assert_eq!(parse_a_response(&resp, 0x9999, "proxy.example.com"), None);
    }

    #[test]
    fn rejects_pointer_loops_nxdomain_and_overlong_wire_names() {
        let overlong = format!(
            "{}.{}.{}.{}.{}",
            "a".repeat(60),
            "b".repeat(60),
            "c".repeat(60),
            "d".repeat(60),
            "e".repeat(20)
        );
        assert!(encode_a_query(1, &overlong).is_none());

        let mut bad = encode_a_query(7, "a.example").unwrap();
        bad[2] = 0x81;
        bad[3] = 0x83; // NXDOMAIN
        bad[6..8].copy_from_slice(&1u16.to_be_bytes());
        assert_eq!(parse_a_response(&bad, 7, "a.example"), None);

        // Self-referencing compression pointer in answer name.
        let mut loop_pkt = encode_a_query(8, "a.example").unwrap();
        loop_pkt[2] = 0x81;
        loop_pkt[3] = 0x80;
        loop_pkt[6..8].copy_from_slice(&1u16.to_be_bytes());
        let ptr = u16::try_from(loop_pkt.len()).unwrap() | 0xC000;
        loop_pkt.extend_from_slice(&ptr.to_be_bytes());
        assert_eq!(parse_a_response(&loop_pkt, 8, "a.example"), None);
    }
}
