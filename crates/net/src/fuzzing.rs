//! Entry points for the fuzz targets in `fuzz/` (feature `fuzzing`, never on in
//! a build of the app): every reader here of what the guest or the network
//! sends, called the way the stack calls it.

use std::io;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Instant;

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

use crate::block::{Blocked, Blocklist};
use crate::entry::dns_wire;
use crate::exit::{Auth, Host, Target, http, socks5};
use crate::fakeip::FakeIps;
use crate::wg::nat::{Headers, Nat};
use crate::{Why, dns, sniff};

pub use crate::sniff::{Hello, Peek, Peek2};

/// The name a connection's first bytes ask for (what the stream exits block by).
pub fn first_name(b: &[u8]) -> Peek {
    sniff::first_name(b)
}

/// A whole TLS client hello (what the journal decides by).
pub fn hello(b: &[u8]) -> Peek2 {
    sniff::hello(b)
}

/// The guest resolver's reply to a datagram, with a fake address pool and one
/// blocked name, as the stack answers it.
pub fn resolver_reply(query: &[u8], allow_onion: bool) -> Option<Vec<u8>> {
    let blocked = Blocklist::new(&[Blocked {
        name: "blocked.example".into(),
        why: Why::BlockedByList,
    }]);
    let mut fake = FakeIps::default();
    let answered = dns::answer_for_exit(
        query,
        Some(&mut fake),
        &blocked,
        Instant::now(),
        allow_onion,
        |_| false,
    )?;
    Some(answered.reply)
}

/// The name of a query, as the `WireGuard` path reads it before tunnelling it.
pub fn queried_name(query: &[u8]) -> Option<String> {
    dns::queried_name(query)
}

/// The A reply to `query` for an address the name stands for here.
pub fn answer_with(query: &[u8]) -> Option<Vec<u8>> {
    dns::answer_with(query, Ipv4Addr::new(198, 18, 0, 1))
}

/// A query for `name` as the tunnel's resolver gets it (`None`: not a name).
pub fn encode_query(id: u16, name: &str, aaaa: bool) -> Option<Vec<u8>> {
    dns_wire::encode_query(id, name, if aaaa { 28 } else { 1 })
}

/// The IPv4 answers of a resolver's response to query `id` for `name`.
pub fn a_answers(msg: &[u8], id: u16, name: &str) -> Option<Vec<Ipv4Addr>> {
    dns_wire::parse_a_answers(msg, id, name)
}

/// The IPv6 answers of a resolver's response to query `id` for `name`.
pub fn aaaa_answers(msg: &[u8], id: u16, name: &str) -> Option<Vec<Ipv6Addr>> {
    dns_wire::parse_aaaa_answers(msg, id, name)
}

/// The address rewriting of the `WireGuard` exit, one side per packet: `true`
/// for a packet from the guest, `false` for one from the tunnel.
#[derive(Debug)]
pub struct PacketNat(Nat);

impl Default for PacketNat {
    fn default() -> Self {
        Self(Nat::new(
            Ipv4Addr::new(10, 0, 2, 15),
            Ipv4Addr::new(10, 66, 0, 2),
            Ipv4Addr::new(10, 66, 0, 1),
            1420,
        ))
    }
}

impl PacketNat {
    /// The packet rewritten in place, its headers if it passes.
    pub fn pass(&mut self, packet: &mut [u8], from_guest: bool) -> Option<Headers> {
        let now = Instant::now();
        self.0.tick(now);
        if from_guest {
            self.0.outbound(packet, now)
        } else {
            self.0.inbound(packet, now)
        }
    }
}

/// The headers of a raw IPv4 packet.
pub fn ipv4_headers(packet: &[u8]) -> Option<Headers> {
    crate::wg::nat::headers(packet)
}

/// A SOCKS5 proxy's side of the handshake is `reply`: did it connect?
pub fn socks5_connect(reply: &[u8], login: bool, by_name: bool) -> bool {
    let (target, auth) = proxy_ask(login, by_name);
    run(socks5::handshake(Scripted(reply), &target, auth.as_ref())).is_ok_and(|r| r.is_ok())
}

/// An HTTP proxy's answer to CONNECT is `reply`: the early bytes it kept, if
/// it connected.
pub fn http_connect(reply: &[u8], login: bool) -> Option<Vec<u8>> {
    let (target, auth) = proxy_ask(login, true);
    let reader = run(http::handshake(Scripted(reply), &target, auth.as_ref()))
        .ok()?
        .ok()?;
    Some(reader.buffer().to_vec())
}

fn proxy_ask(login: bool, by_name: bool) -> (Target, Option<Auth>) {
    let host = if by_name {
        Host::Name("example.com".into())
    } else {
        Host::Ip(Ipv4Addr::new(192, 0, 2, 1))
    };
    let auth = login.then(|| Auth {
        user: "user".into(),
        password: "password".into(),
    });
    (Target { host, port: 443 }, auth)
}

fn run<F: Future>(f: F) -> io::Result<F::Output> {
    let rt = tokio::runtime::Builder::new_current_thread().build()?;
    Ok(rt.block_on(f))
}

/// A peer that answers with the given bytes, then ends; what is written to it
/// goes nowhere.
struct Scripted<'a>(&'a [u8]);

impl AsyncRead for Scripted<'_> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let n = self.0.len().min(buf.remaining());
        let (now, later) = self.0.split_at(n);
        buf.put_slice(now);
        self.0 = later;
        Poll::Ready(Ok(()))
    }
}

impl AsyncWrite for Scripted<'_> {
    fn poll_write(self: Pin<&mut Self>, _: &mut Context<'_>, b: &[u8]) -> Poll<io::Result<usize>> {
        Poll::Ready(Ok(b.len()))
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}
