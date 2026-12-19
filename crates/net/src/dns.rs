//! The guest's resolver. It never asks anyone: every A query gets a fake address from
//! 198.18.0.0/15 that stands for the name, and a connection to that address is made
//! to the name through the exit. So no lookup leaves the host before a connection
//! does, and the exit (or the proxy behind it) resolves the name itself.

use std::net::Ipv4Addr;

use std::time::Instant;

use crate::Why;
use crate::block::Blocklist;
use crate::fakeip::{FakeIps, TTL_S};
use crate::policy;

const HEADER_LEN: usize = 12;
const TYPE_A: u16 = 1;
const CLASS_IN: u16 = 1;
const OPCODE_QUERY: u8 = 0;
const RCODE_OK: u8 = 0;
const RCODE_FORMAT_ERROR: u8 = 1;
const RCODE_SERVER_FAILURE: u8 = 2;
const RCODE_NAME_ERROR: u8 = 3;
const RCODE_NOT_IMPLEMENTED: u8 = 4;
/// A compression pointer to the question's name, right after the header.
const NAME_POINTER: [u8; 2] = [0xC0, 0x0C];

/// What the resolver did with one query, for the connection log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answered {
    pub reply: Vec<u8>,
    /// Set when the name was refused.
    pub refused: Option<(String, Why)>,
}

struct Question<'a> {
    name: String,
    qtype: u16,
    qclass: u16,
    /// The question exactly as asked (case kept: some resolvers check it).
    raw: &'a [u8],
}

fn parse_question(msg: &[u8]) -> Option<Question<'_>> {
    let mut i = HEADER_LEN;
    let mut labels = Vec::new();
    loop {
        let len = usize::from(*msg.get(i)?);
        if len == 0 {
            i += 1;
            break;
        }
        // Compression in a question, or an oversized label: not a query we answer.
        if len > 63 {
            return None;
        }
        let label = msg.get(i + 1..i + 1 + len)?;
        labels.push(String::from_utf8_lossy(label).to_ascii_lowercase());
        i += 1 + len;
    }
    let fixed = msg.get(i..i + 4)?;
    Some(Question {
        name: labels.join("."),
        qtype: u16::from_be_bytes([fixed[0], fixed[1]]),
        qclass: u16::from_be_bytes([fixed[2], fixed[3]]),
        raw: &msg[HEADER_LEN..i + 4],
    })
}

fn reply(query: &[u8], question: &[u8], rcode: u8, answer: Option<Ipv4Addr>) -> Vec<u8> {
    let mut r = Vec::with_capacity(HEADER_LEN + question.len() + 16);
    r.extend_from_slice(&query[0..2]);
    // QR set; opcode and RD copied; RA set.
    r.push(0x80 | (query[2] & 0x79));
    r.push(0x80 | (rcode & 0x0F));
    let qdcount: u16 = u16::from(!question.is_empty());
    let ancount: u16 = u16::from(answer.is_some());
    r.extend_from_slice(&qdcount.to_be_bytes());
    r.extend_from_slice(&ancount.to_be_bytes());
    r.extend_from_slice(&[0, 0, 0, 0]);
    r.extend_from_slice(question);
    if let Some(ip) = answer {
        r.extend_from_slice(&NAME_POINTER);
        r.extend_from_slice(&TYPE_A.to_be_bytes());
        r.extend_from_slice(&CLASS_IN.to_be_bytes());
        r.extend_from_slice(&TTL_S.to_be_bytes());
        r.extend_from_slice(&4u16.to_be_bytes());
        r.extend_from_slice(&ip.octets());
    }
    r
}

/// The answer to a query (one that [`queried_name`] read) for a name that stands
/// for `ip` here: its A record, no other.
pub fn answer_with(query: &[u8], ip: Ipv4Addr) -> Option<Vec<u8>> {
    let q = parse_question(query)?;
    let a = q.qtype == TYPE_A && q.qclass == CLASS_IN;
    Some(reply(query, q.raw, RCODE_OK, a.then_some(ip)))
}

/// The name a query asks for (lowercase), if it is a well-formed query of one
/// question: the WireGuard path looks at it before the query goes through the tunnel.
pub fn queried_name(query: &[u8]) -> Option<String> {
    let header_ok = query.len() >= HEADER_LEN
        && query[2] & 0x80 == 0
        && (query[2] >> 3) & 0x0F == OPCODE_QUERY
        && u16::from_be_bytes([query[4], query[5]]) == 1;
    header_ok.then(|| parse_question(query)).flatten().map(|q| q.name)
}

/// Answers one query datagram; `None` for anything that is not a query. `in_use`
/// says which fake addresses have connections (see [`FakeIps::address`]). A name on
/// `blocked` does not exist, whatever the record type, so nothing ever connects to it.
/// Without `fake` (behind a packet exit, whose resolver is the tunnel's) the resolver
/// only refuses: any other query fails, so a query that reached it by mistake (the
/// tunnel being down) never gets an address that leads nowhere.
#[cfg(test)]
pub fn answer(
    query: &[u8],
    fake: Option<&mut FakeIps>,
    blocked: &Blocklist,
    now: Instant,
    in_use: impl Fn(Ipv4Addr) -> bool,
) -> Option<Answered> {
    answer_for_exit(query, fake, blocked, now, false, in_use)
}

/// Like [`answer`], with `allow_onion` enabled only for Tor exits so `.onion` v3
/// hostnames get fake IPs on Tor exits and are refused fail-closed everywhere else.
pub fn answer_for_exit(
    query: &[u8],
    fake: Option<&mut FakeIps>,
    blocked: &Blocklist,
    now: Instant,
    allow_onion: bool,
    in_use: impl Fn(Ipv4Addr) -> bool,
) -> Option<Answered> {
    if query.len() < HEADER_LEN || query[2] & 0x80 != 0 {
        return None;
    }
    let plain = |reply| Answered { reply, refused: None };
    let opcode = (query[2] >> 3) & 0x0F;
    let qdcount = u16::from_be_bytes([query[4], query[5]]);
    if opcode != OPCODE_QUERY {
        return Some(plain(reply(query, &[], RCODE_NOT_IMPLEMENTED, None)));
    }
    let Some(q) = parse_question(query).filter(|_| qdcount == 1) else {
        return Some(plain(reply(query, &[], RCODE_FORMAT_ERROR, None)));
    };
    let why = policy::check_name_for_exit(&q.name, allow_onion)
        .map(Why::Policy)
        .or_else(|| blocked.check(&q.name).cloned());
    if let Some(why) = why {
        return Some(Answered {
            reply: reply(query, q.raw, RCODE_NAME_ERROR, None),
            refused: Some((q.name, why)),
        });
    }
    if q.qtype != TYPE_A || q.qclass != CLASS_IN {
        // AAAA and every other type: the name exists, without such records (no IPv6).
        return Some(plain(reply(query, q.raw, RCODE_OK, None)));
    }
    Some(plain(match fake.and_then(|f| f.address(&q.name, now, in_use)) {
        Some(ip) => reply(query, q.raw, RCODE_OK, Some(ip)),
        None => reply(query, q.raw, RCODE_SERVER_FAILURE, None),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::Refusal;

    const TYPE_AAAA: u16 = 28;

    fn query(id: u16, name: &str, qtype: u16) -> Vec<u8> {
        let mut q = id.to_be_bytes().to_vec();
        q.extend_from_slice(&[0x01, 0x20, 0, 1, 0, 0, 0, 0, 0, 1]);
        for label in name.split('.') {
            q.push(u8::try_from(label.len()).unwrap());
            q.extend_from_slice(label.as_bytes());
        }
        q.push(0);
        q.extend_from_slice(&qtype.to_be_bytes());
        q.extend_from_slice(&CLASS_IN.to_be_bytes());
        // An EDNS record the answer leaves out.
        q.extend_from_slice(&[0, 0, 41, 4, 0xd0, 0, 0, 0, 0, 0, 0]);
        q
    }

    fn rcode(r: &[u8]) -> u8 {
        r[3] & 0x0F
    }

    fn ancount(r: &[u8]) -> u16 {
        u16::from_be_bytes([r[6], r[7]])
    }

    fn a_record(r: &[u8]) -> Ipv4Addr {
        let o = &r[r.len() - 4..];
        Ipv4Addr::new(o[0], o[1], o[2], o[3])
    }

    fn ask(q: &[u8], fake: &mut FakeIps) -> Option<Answered> {
        answer(q, Some(fake), &Blocklist::default(), Instant::now(), |_| false)
    }

    #[test]
    fn a_queries_get_a_stable_fake_address_per_name() {
        let mut fake = FakeIps::default();
        crate::fixtures_out::save("dns-query-a.bin", &query(7, "Example.COM", TYPE_A));
        let a = ask(&query(7, "Example.COM", TYPE_A), &mut fake).unwrap();
        assert_eq!(&a.reply[0..2], &7u16.to_be_bytes());
        assert_eq!((rcode(&a.reply), ancount(&a.reply)), (RCODE_OK, 1));
        let ip = a_record(&a.reply);
        assert!(FakeIps::contains(ip), "{ip}");
        assert_eq!(fake.name(ip).as_deref(), Some("example.com"));
        let again = ask(&query(8, "example.com", TYPE_A), &mut fake).unwrap();
        assert_eq!(a_record(&again.reply), ip);
        let other = ask(&query(9, "github.com", TYPE_A), &mut fake).unwrap();
        assert_ne!(a_record(&other.reply), ip);
    }

    #[test]
    fn the_question_is_echoed_with_its_case() {
        let mut fake = FakeIps::default();
        let q = query(1, "ExAmple.com", TYPE_A);
        let r = ask(&q, &mut fake).unwrap().reply;
        let question_len = q.len() - HEADER_LEN - 11;
        assert_eq!(
            r[HEADER_LEN..HEADER_LEN + question_len],
            q[HEADER_LEN..HEADER_LEN + question_len]
        );
    }

    #[test]
    fn aaaa_and_other_types_are_empty_and_hand_out_nothing() {
        let mut fake = FakeIps::default();
        for t in [TYPE_AAAA, 15, 16, 65] {
            let r = ask(&query(1, "example.com", t), &mut fake).unwrap().reply;
            assert_eq!((rcode(&r), ancount(&r)), (RCODE_OK, 0), "type {t}");
        }
        assert_eq!(fake.len(), 0);
    }

    #[test]
    fn local_names_do_not_exist_and_are_reported() {
        let mut fake = FakeIps::default();
        let a = ask(&query(1, "printer.local", TYPE_A), &mut fake).unwrap();
        assert_eq!((rcode(&a.reply), ancount(&a.reply)), (RCODE_NAME_ERROR, 0));
        assert_eq!(
            a.refused,
            Some(("printer.local".into(), Why::Policy(Refusal::LocalName)))
        );
    }

    #[test]
    fn blocked_names_do_not_exist_for_any_type_and_say_why() {
        let mut fake = FakeIps::default();
        let blocked = Blocklist::new(&[crate::block::Blocked {
            name: "statsig.anthropic.com".into(),
            why: Why::BlockedByPreset("claude-code".into()),
        }]);
        for (name, t) in [
            ("statsig.anthropic.com", TYPE_A),
            ("x.statsig.anthropic.com", TYPE_AAAA),
        ] {
            let a = answer(
                &query(1, name, t),
                Some(&mut fake),
                &blocked,
                Instant::now(),
                |_| false,
            )
            .unwrap();
            assert_eq!(
                (rcode(&a.reply), ancount(&a.reply)),
                (RCODE_NAME_ERROR, 0),
                "{name}"
            );
            let (n, why) = a.refused.unwrap();
            assert_eq!((n.as_str(), why.preset()), (name, Some("claude-code")));
        }
        let api = answer(
            &query(2, "api.anthropic.com", TYPE_A),
            Some(&mut fake),
            &blocked,
            Instant::now(),
            |_| false,
        );
        assert_eq!(api.unwrap().refused, None);
        assert_eq!(fake.len(), 1, "only the allowed name got an address");
        let refusing_only = answer(
            &query(4, "api.anthropic.com", TYPE_A),
            None,
            &blocked,
            Instant::now(),
            |_| false,
        );
        assert_eq!(rcode(&refusing_only.unwrap().reply), RCODE_SERVER_FAILURE);
        assert_eq!(
            queried_name(&query(3, "Statsig.Anthropic.com", TYPE_A)).as_deref(),
            Some("statsig.anthropic.com")
        );
        assert_eq!(queried_name(&[0; 4]), None);
    }

    #[test]
    fn garbage_and_answers_are_not_answered_as_queries() {
        let mut fake = FakeIps::default();
        assert_eq!(ask(&[1, 2, 3], &mut fake), None);
        let mut response = query(1, "example.com", TYPE_A);
        response[2] |= 0x80;
        assert_eq!(ask(&response, &mut fake), None);
        let truncated = &query(1, "example.com", TYPE_A)[..16];
        assert_eq!(
            rcode(&ask(truncated, &mut fake).unwrap().reply),
            RCODE_FORMAT_ERROR
        );
    }

    #[test]
    fn a_full_table_fails_the_query_instead_of_reusing_a_cached_address() {
        let mut fake = FakeIps::with_capacity(1);
        ask(&query(1, "a.example", TYPE_A), &mut fake).unwrap();
        let r = ask(&query(2, "b.example", TYPE_A), &mut fake).unwrap().reply;
        assert_eq!((rcode(&r), ancount(&r)), (RCODE_SERVER_FAILURE, 0));
    }

    /// Whatever bytes arrive, the resolver answers or ignores them; it never panics
    /// and never answers more than one record.
    #[test]
    fn random_datagrams_never_break_the_resolver() {
        let mut fake = FakeIps::default();
        let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        for round in 0..20_000 {
            let len = usize::try_from(next() % 80).unwrap();
            let mut msg: Vec<u8> = (0..len).map(|_| next().to_le_bytes()[0]).collect();
            if round % 2 == 0 && msg.len() > 12 {
                // Half of them look like queries, to get past the header checks.
                msg[2] = 1;
                msg[4..6].copy_from_slice(&[0, 1]);
            }
            if let Some(a) = ask(&msg, &mut fake) {
                assert!(ancount(&a.reply) <= 1);
            }
        }
    }
}
