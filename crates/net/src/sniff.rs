//! The name a connection's first bytes ask for: the server name of a TLS client
//! hello, or the `Host` of an HTTP request. The stream exits terminate every guest
//! connection, so they can refuse one that reaches a blocked service by address
//! (or behind another name) before its first byte leaves.

/// Bytes looked at before giving up: a client hello with post-quantum key shares is
/// about 2 KiB, a request's headers rarely more.
pub const PEEK_MAX: usize = 8 * 1024;

const TLS_HANDSHAKE: u8 = 0x16;
const CLIENT_HELLO: u8 = 1;
const RECORD_HEADER: usize = 5;
const SERVER_NAME_EXT: u16 = 0;
const HOST_NAME: u8 = 0;
/// Version (2) and random (32) before the session id in a client hello.
const HELLO_FIXED: usize = 34;

#[derive(Debug, PartialEq, Eq)]
pub enum Peek {
    /// Not enough yet to tell.
    More,
    /// The name asked for (lowercase, without port or trailing dot).
    Name(String),
    /// No name to find: another protocol, or one without a name.
    None,
}

pub fn first_name(b: &[u8]) -> Peek {
    match b.first() {
        None => Peek::More,
        Some(&TLS_HANDSHAKE) => tls(b),
        Some(c) if c.is_ascii_uppercase() => http(b),
        Some(_) => Peek::None,
    }
}

fn be16(b: &[u8], at: usize) -> Option<usize> {
    Some(usize::from(u16::from_be_bytes([*b.get(at)?, *b.get(at + 1)?])))
}

fn tls(b: &[u8]) -> Peek {
    let Some(len) = be16(b, 3) else { return Peek::More };
    let Some(record) = b.get(RECORD_HEADER..RECORD_HEADER + len) else {
        return Peek::More;
    };
    hello_name(record).map_or(Peek::None, Peek::Name)
}

/// The server name of a client hello that fits its first record.
fn hello_name(r: &[u8]) -> Option<String> {
    if *r.first()? != CLIENT_HELLO {
        return None;
    }
    let mut at = 4 + HELLO_FIXED;
    at += 1 + usize::from(*r.get(at)?); // session id
    at += 2 + be16(r, at)?; // cipher suites
    at += 1 + usize::from(*r.get(at)?); // compression methods
    let end = (at + 2 + be16(r, at)?).min(r.len());
    at += 2;
    while at + 4 <= end {
        let (kind, len) = (be16(r, at)?, be16(r, at + 2)?);
        let body = r.get(at + 4..at + 4 + len)?;
        if kind == usize::from(SERVER_NAME_EXT) {
            return hello_name_ext(body);
        }
        at += 4 + len;
    }
    None
}

/// A whole client hello, as the journal decides on it (ADR 0025).
#[derive(Debug, PartialEq, Eq)]
pub struct Hello {
    /// Bytes of the record that carried it.
    pub len: usize,
    pub name: Option<String>,
    /// The protocols it offers (ALPN), if it says.
    pub alpn: Option<Vec<Vec<u8>>>,
    /// Its shape: version, cipher suites and the set of extension types,
    /// without GREASE, hashed. The same tool's hellos share it.
    pub shape: u64,
    /// It offers delegated credentials, which only NSS does among the TLS
    /// libraries here: a browser of the Firefox family, which keeps its own
    /// trusted authorities.
    pub own_store: bool,
}

/// The client hello in `b` once its record is whole; `No` when `b` holds no
/// hello, or one spread over records.
pub fn hello(b: &[u8]) -> Peek2 {
    match b.first() {
        None => return Peek2::More,
        Some(&TLS_HANDSHAKE) => {}
        Some(_) => return Peek2::No,
    }
    let Some(len) = be16(b, 3) else { return Peek2::More };
    let Some(r) = b.get(RECORD_HEADER..RECORD_HEADER + len) else {
        return Peek2::More;
    };
    parse_hello(r, RECORD_HEADER + len).map_or(Peek2::No, Peek2::Hello)
}

/// What [`hello`] found so far.
#[derive(Debug, PartialEq, Eq)]
pub enum Peek2 {
    More,
    Hello(Hello),
    No,
}

const ALPN_EXT: usize = 16;
/// RFC 9345; sent by NSS (Firefox) and by none of the tools' TLS libraries.
const DELEGATED_CREDENTIALS_EXT: usize = 34;

/// GREASE values (RFC 8701) say nothing of the client and change per hello.
fn grease(v: usize) -> bool {
    v & 0x0f0f == 0x0a0a
}

fn fnv(h: &mut u64, v: usize) {
    for byte in u16::try_from(v).unwrap_or(u16::MAX).to_be_bytes() {
        *h ^= u64::from(byte);
        *h = h.wrapping_mul(0x0100_0000_01b3);
    }
}

fn parse_hello(r: &[u8], len: usize) -> Option<Hello> {
    if *r.first()? != CLIENT_HELLO || 4 + be16(r, 2)? + (usize::from(r[1]) << 16) > r.len() {
        return None;
    }
    let mut shape: u64 = 0xcbf2_9ce4_8422_2325;
    fnv(&mut shape, be16(r, 4)?);
    let mut at = 4 + HELLO_FIXED;
    at += 1 + usize::from(*r.get(at)?);
    let suites = be16(r, at)?;
    for i in (0..suites).step_by(2) {
        let s = be16(r, at + 2 + i)?;
        if !grease(s) {
            fnv(&mut shape, s);
        }
    }
    at += 2 + suites;
    at += 1 + usize::from(*r.get(at)?);
    let end = (at + 2 + be16(r, at)?).min(r.len());
    at += 2;
    let (mut name, mut alpn, mut named) = (None, None, false);
    // Some clients shuffle their extensions on every hello: their set is the shape.
    let mut kinds = Vec::new();
    while at + 4 <= end {
        let (kind, n) = (be16(r, at)?, be16(r, at + 2)?);
        let body = r.get(at + 4..at + 4 + n)?;
        if !grease(kind) {
            kinds.push(kind);
        }
        // The first server name extension, as the stream exits read it.
        if kind == usize::from(SERVER_NAME_EXT) && !named {
            named = true;
            name = hello_name_ext(body);
        } else if kind == ALPN_EXT {
            let mut list = Vec::new();
            let mut i = 2;
            while i < body.len() {
                let l = usize::from(body[i]);
                list.push(body.get(i + 1..i + 1 + l)?.to_vec());
                i += 1 + l;
            }
            alpn = Some(list);
        }
        at += 4 + n;
    }
    let own_store = kinds.contains(&DELEGATED_CREDENTIALS_EXT);
    kinds.sort_unstable();
    for k in kinds {
        fnv(&mut shape, k);
    }
    Some(Hello {
        len,
        name,
        alpn,
        shape,
        own_store,
    })
}

fn hello_name_ext(body: &[u8]) -> Option<String> {
    let mut i = 2;
    while i + 3 <= body.len() {
        let n = be16(body, i + 1)?;
        let name = body.get(i + 3..i + 3 + n)?;
        if body[i] == HOST_NAME {
            return normal(std::str::from_utf8(name).ok()?);
        }
        i += 3 + n;
    }
    None
}

const MAX_HTTP_METHOD: usize = 16;

fn http(b: &[u8]) -> Peek {
    let method_len = b.iter().position(|&c| c == b' ').unwrap_or(b.len());
    if method_len == 0 || method_len > MAX_HTTP_METHOD || !b[..method_len].iter().all(u8::is_ascii_uppercase)
    {
        return Peek::None;
    }
    let Some(nl) = b.iter().position(|&c| c == b'\n') else {
        return if b.len() >= PEEK_MAX {
            Peek::None
        } else {
            Peek::More
        };
    };
    let line = b[..nl].strip_suffix(b"\r").unwrap_or(&b[..nl]);
    if !line.windows(8).any(|w| w == b" HTTP/1.") {
        return Peek::None;
    }
    let Some(end) = b.windows(4).position(|w| w == b"\r\n\r\n") else {
        return Peek::More;
    };
    let head = String::from_utf8_lossy(&b[..end]);
    head.split("\r\n")
        .skip(1)
        .filter_map(|line| line.split_once(':'))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case("host"))
        .and_then(|(_, v)| normal(host_part(v.trim())))
        .map_or(Peek::None, Peek::Name)
}

/// `host[:port]` or `[v6]:port` without the port.
fn host_part(v: &str) -> &str {
    if v.starts_with('[') {
        return v;
    }
    v.rsplit_once(':').map_or(v, |(h, _)| h)
}

fn normal(name: &str) -> Option<String> {
    let name = name.trim_end_matches('.').to_ascii_lowercase();
    (!name.is_empty()).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A client hello with an SNI extension after another one, as browsers send.
    fn hello(name: &str) -> Vec<u8> {
        hello_with(name, &[])
    }

    /// The same with `extra` extensions first.
    fn hello_with(name: &str, extra: &[u8]) -> Vec<u8> {
        let mut sni = vec![0, 0];
        let list_len = u16::try_from(name.len() + 3).unwrap();
        let mut list = list_len.to_be_bytes().to_vec();
        list.push(HOST_NAME);
        list.extend_from_slice(&u16::try_from(name.len()).unwrap().to_be_bytes());
        list.extend_from_slice(name.as_bytes());
        sni.extend_from_slice(&u16::try_from(list.len()).unwrap().to_be_bytes());
        sni.extend_from_slice(&list);
        let other = [0x00, 0x17, 0x00, 0x00]; // extended master secret, empty
        let mut exts = extra.to_vec();
        exts.extend_from_slice(&other);
        exts.extend_from_slice(&sni);
        let mut body = vec![3, 3];
        body.extend_from_slice(&[7; 32]);
        body.extend_from_slice(&[32]);
        body.extend_from_slice(&[9; 32]);
        body.extend_from_slice(&[0, 2, 0x13, 0x01, 1, 0]);
        body.extend_from_slice(&u16::try_from(exts.len()).unwrap().to_be_bytes());
        body.extend_from_slice(&exts);
        let mut hs = vec![CLIENT_HELLO, 0];
        hs.extend_from_slice(&u16::try_from(body.len()).unwrap().to_be_bytes());
        hs.extend_from_slice(&body);
        let mut rec = vec![TLS_HANDSHAKE, 3, 1];
        rec.extend_from_slice(&u16::try_from(hs.len()).unwrap().to_be_bytes());
        rec.extend_from_slice(&hs);
        rec
    }

    #[test]
    fn the_server_name_of_a_tls_hello_is_found_once_it_is_whole() {
        let h = hello("Statsig.Anthropic.com");
        crate::fixtures_out::save("tls-hello.bin", &h);
        assert_eq!(first_name(&h), Peek::Name("statsig.anthropic.com".into()));
        assert_eq!(first_name(&h[..h.len() - 1]), Peek::More);
        assert_eq!(first_name(&h[..3]), Peek::More);
    }

    #[test]
    fn a_hello_offering_delegated_credentials_is_a_browsers() {
        let parsed = |b: &[u8]| {
            match super::hello(b) {
                Peek2::Hello(h) => Some(h),
                _ => None,
            }
            .unwrap()
        };
        assert!(!parsed(&hello("a.test")).own_store);
        // delegated_credentials, with one signature scheme.
        let nss = parsed(&hello_with(
            "a.test",
            &[0x00, 0x22, 0x00, 0x04, 0x00, 0x02, 0x04, 0x03],
        ));
        assert!(nss.own_store);
        assert_eq!(nss.name.as_deref(), Some("a.test"));
    }

    /// Caught by the `tls_sni` fuzz target's check: with two server name extensions
    /// the blocker read the first and the journal the last.
    #[test]
    fn a_second_server_name_extension_is_not_the_name() {
        let mut first = vec![0, 0, 0, 15, 0, 13, HOST_NAME, 0, 10];
        first.extend_from_slice(b"first.test");
        let h = hello_with("second.test", &first);
        assert_eq!(first_name(&h), Peek::Name("first.test".into()));
        let journal = match super::hello(&h) {
            Peek2::Hello(parsed) => parsed.name,
            _ => None,
        };
        assert_eq!(journal.as_deref(), Some("first.test"));
    }

    #[test]
    fn the_host_of_an_http_request_is_found_without_its_port() {
        let r = b"GET / HTTP/1.1\r\nUser-Agent: x\r\nhost: Example.com:8080\r\n\r\n";
        assert_eq!(first_name(r), Peek::Name("example.com".into()));
        assert_eq!(first_name(&r[..20]), Peek::More);
        assert_eq!(first_name(b"GET / HTTP/1.0\r\n\r\n"), Peek::None);
    }

    #[test]
    fn other_protocols_have_no_name() {
        assert_eq!(first_name(b"SSH-2.0-OpenSSH_10.0\r\n"), Peek::None);
        assert_eq!(first_name(&[0, 1, 2]), Peek::None);
        assert_eq!(first_name(b""), Peek::More);
    }

    #[test]
    fn non_http_uppercase_verb_protocols_release_immediately() {
        for cmd in [
            b"GET mykey\r\n".as_slice(),
            b"EHLO host\r\n".as_slice(),
            b"SELECT 0\r\n".as_slice(),
            b"USER alice\r\n".as_slice(),
            b"GET mykey\n".as_slice(),
            b"VERYVERYLONGVERBX / HTTP/1.1\r\n".as_slice(),
        ] {
            assert_eq!(
                first_name(cmd),
                Peek::None,
                "must not stall on {:?}",
                String::from_utf8_lossy(cmd)
            );
        }
        assert_eq!(
            first_name(b"GET / HTTP/1.1\r\nHost: example.com\r\n\r\n"),
            Peek::Name("example.com".into())
        );
        // Split / partial first line without `\n` still waits for more bytes.
        assert_eq!(first_name(b"GET / HTTP/1.1"), Peek::More);
        assert_eq!(first_name(b"GET "), Peek::More);
        // Oversized first line without `\n` stops waiting.
        let mut huge = b"GET /".to_vec();
        huge.resize(PEEK_MAX, b'a');
        assert_eq!(first_name(&huge), Peek::None);
    }

    /// Cost per connection of finding the name (run in release with `--ignored
    /// --nocapture`).
    #[test]
    #[ignore = "a measurement, not a check"]
    fn measure_first_name_cost() {
        let h = hello("statsig.anthropic.com");
        let rounds: u32 = 1_000_000;
        let t = std::time::Instant::now();
        for _ in 0..rounds {
            assert!(matches!(first_name(std::hint::black_box(&h)), Peek::Name(_)));
        }
        eprintln!("{:?} per client hello", t.elapsed() / rounds);
    }

    /// Whatever arrives, the parser answers without panicking.
    #[test]
    fn random_bytes_never_break_it() {
        let mut x: u64 = 0x2545_F491_4F6C_DD1D;
        for round in 0..20_000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let len = usize::try_from(x % 300).unwrap();
            let mut b: Vec<u8> = (0..len).map(|i| (x >> (i % 56)).to_le_bytes()[0]).collect();
            if round % 2 == 0 && !b.is_empty() {
                b[0] = TLS_HANDSHAKE;
            }
            let _ = first_name(&b);
        }
    }
}
