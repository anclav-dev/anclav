//! A name looked up through the far end itself (ADR 0035): DNS over HTTPS
//! (RFC 8484) to a public resolver, reached through the same path the guest's
//! connection takes. The answer can then be checked before the far end is asked to
//! connect, no resolver of this computer or its network hears the name, and the
//! answer fits where the traffic leaves. HTTPS on port 443 passes every proxy that
//! carries the guest's web traffic at all.

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rustls::ClientConfig;
use rustls::pki_types::ServerName;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio_rustls::TlsConnector;

use super::{ExitError, Host, Target};
use crate::entry::dns_wire;
use crate::guard::Open;
use crate::policy::Refusal;
use crate::why::Why;

const HTTPS_PORT: u16 = 443;
/// One resolver's whole answer, the far end's connection included.
const ASK_TIMEOUT: Duration = Duration::from_secs(8);
/// A DNS message over HTTPS with its head: an A answer is far smaller.
const REPLY_MAX: usize = 8 * 1024;
const READ_CHUNK: usize = 2048;

/// The resolvers asked, in order, and the roots their certificates are checked
/// against (`None`: Mozilla's, compiled in).
#[derive(Debug, Clone)]
pub(crate) struct Resolvers {
    servers: Vec<(Ipv4Addr, String)>,
    tls: Option<Arc<ClientConfig>>,
}

/// The public resolvers asked, in order, through the far end (ADR 0035): by
/// address, so nothing has to be looked up to reach them, and both answer
/// DNS-over-HTTPS over HTTP/1.1. The one place to change them; a per-exit choice
/// (such as the SSH server's own resolver) can replace this list later.
pub(crate) const PUBLIC_RESOLVERS: [(Ipv4Addr, &str); 2] = [
    (Ipv4Addr::new(1, 1, 1, 1), "cloudflare-dns.com"),
    (Ipv4Addr::new(8, 8, 8, 8), "dns.google"),
];

impl Default for Resolvers {
    fn default() -> Self {
        Self {
            servers: PUBLIC_RESOLVERS
                .iter()
                .map(|(ip, name)| (*ip, (*name).to_owned()))
                .collect(),
            tls: None,
        }
    }
}

impl Resolvers {
    #[cfg(test)]
    pub(crate) fn new(servers: Vec<(Ipv4Addr, String)>, tls: Arc<ClientConfig>) -> Self {
        Self {
            servers,
            tls: Some(tls),
        }
    }
}

fn failed(what: impl std::fmt::Display) -> ExitError {
    ExitError::Resolve(io::Error::other(what.to_string()))
}

/// What a name points to: its IPv4 addresses and, when asked (`with_v6`), its IPv6 ones.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Answers {
    pub v4: Vec<Ipv4Addr>,
    pub v6: Vec<Ipv6Addr>,
    /// `AAAA` was asked too: `v6` is the whole answer, not just left empty.
    pub with_v6: bool,
}

/// `name`'s IPv4 addresses, and its IPv6 ones too with `v6` (for a far end that
/// resolves the name again itself and may connect over either family), asked of
/// each resolver in turn through `open`. The far end itself failing ends it at
/// once: no other resolver gets through either.
pub(crate) async fn through(
    name: &str,
    resolvers: &Resolvers,
    open: Open<'_>,
    v6: bool,
) -> Result<Answers, ExitError> {
    let path = |qtype| {
        dns_wire::encode_query(0, name, qtype)
            .map(|q| format!("/dns-query?dns={}", URL_SAFE_NO_PAD.encode(&q)))
            .ok_or(ExitError::Refused(Why::Policy(Refusal::BadName)))
    };
    let (a, aaaa) = (path(dns_wire::TYPE_A)?, path(dns_wire::TYPE_AAAA)?);
    let tls = match &resolvers.tls {
        Some(tls) => Arc::clone(tls),
        None => crate::locate::trusted().map_err(failed)?,
    };
    let mut last = failed("no resolver to ask");
    for (ip, host) in &resolvers.servers {
        let both = async {
            let mut found = Answers {
                with_v6: v6,
                ..Answers::default()
            };
            for addr in ask(open, (*ip, host), &a, name, &tls).await? {
                if let IpAddr::V4(ip) = addr {
                    found.v4.push(ip);
                }
            }
            if v6 {
                for addr in ask(open, (*ip, host), &aaaa, name, &tls).await? {
                    if let IpAddr::V6(ip) = addr {
                        found.v6.push(ip);
                    }
                }
            }
            Ok::<_, ExitError>(found)
        };
        match tokio::time::timeout(ASK_TIMEOUT, both).await {
            Ok(Ok(found)) if found.v4.is_empty() && found.v6.is_empty() => {
                return Err(ExitError::Refused(Why::NoAddress));
            }
            Ok(Ok(found)) => return Ok(found),
            Ok(Err(e)) if e.exit_down() => return Err(e),
            Ok(Err(e)) => last = e,
            Err(_) => last = ExitError::Resolve(io::ErrorKind::TimedOut.into()),
        }
    }
    Err(last)
}

/// One resolver's answer to the query in `path`: empty when the name has no
/// address of the type asked.
async fn ask(
    open: Open<'_>,
    (ip, host): (Ipv4Addr, &str),
    path: &str,
    name: &str,
    tls: &Arc<ClientConfig>,
) -> Result<Vec<IpAddr>, ExitError> {
    let up = open(Target {
        host: Host::Ip(ip),
        port: HTTPS_PORT,
    })
    .await?;
    let server = ServerName::try_from(host.to_owned()).map_err(failed)?;
    let mut s = TlsConnector::from(Arc::clone(tls))
        .connect(server, up.io)
        .await
        .map_err(ExitError::Resolve)?;
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nAccept: application/dns-message\r\nConnection: close\r\n\r\n"
    );
    s.write_all(request.as_bytes())
        .await
        .map_err(ExitError::Resolve)?;
    let mut reply = Vec::with_capacity(READ_CHUNK);
    let mut chunk = [0_u8; READ_CHUNK];
    loop {
        if let Some(body) = body(&reply)? {
            return read_answers(body, name).ok_or_else(|| failed("the resolver's answer is unreadable"));
        }
        if reply.len() > REPLY_MAX {
            return Err(failed("the resolver's answer is too long"));
        }
        let n = s.read(&mut chunk).await.map_err(ExitError::Resolve)?;
        if n == 0 {
            return Err(failed("the resolver closed the connection"));
        }
        reply.extend_from_slice(&chunk[..n]);
    }
}

/// The addresses in a DNS answer for `name`, of whichever type it was asked.
fn read_answers(msg: &[u8], name: &str) -> Option<Vec<IpAddr>> {
    dns_wire::parse_a_answers(msg, 0, name)
        .map(|v4| v4.into_iter().map(IpAddr::V4).collect())
        .or_else(|| {
            dns_wire::parse_aaaa_answers(msg, 0, name).map(|v6| v6.into_iter().map(IpAddr::V6).collect())
        })
}

/// The DNS message in an HTTP reply, once all of it is there.
fn body(reply: &[u8]) -> Result<Option<&[u8]>, ExitError> {
    let mut headers = [httparse::EMPTY_HEADER; 32];
    let mut head = httparse::Response::new(&mut headers);
    let at = match head.parse(reply).map_err(failed)? {
        httparse::Status::Complete(at) => at,
        httparse::Status::Partial => return Ok(None),
    };
    if head.code != Some(200) {
        return Err(failed(format!(
            "the resolver answered {}",
            head.code.unwrap_or_default()
        )));
    }
    let length = head
        .headers
        .iter()
        .find(|h| h.name.eq_ignore_ascii_case("content-length"))
        .and_then(|h| std::str::from_utf8(h.value).ok()?.trim().parse::<usize>().ok())
        .filter(|n| *n <= REPLY_MAX)
        .ok_or_else(|| failed("the resolver's answer has no usable length"))?;
    Ok(reply.get(at..at + length))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aaaa_answers_are_read_as_ipv6_addresses() {
        let mut resp = dns_wire::encode_query(0, "home.example", dns_wire::TYPE_AAAA).unwrap();
        resp[2] = 0x81;
        resp[3] = 0x80;
        resp[6..8].copy_from_slice(&1u16.to_be_bytes());
        resp.extend_from_slice(&[0xC0, 0x0C, 0, 28, 0, 1, 0, 0, 0, 60, 0, 16]);
        resp.extend_from_slice(&Ipv6Addr::LOCALHOST.octets());
        assert_eq!(
            read_answers(&resp, "home.example"),
            Some(vec![IpAddr::V6(Ipv6Addr::LOCALHOST)])
        );
        assert_eq!(read_answers(&resp, "other.example"), None);
    }

    #[test]
    fn an_answer_is_whole_only_with_all_its_body() {
        let head = b"HTTP/1.1 200 OK\r\nContent-Type: application/dns-message\r\nContent-Length: 4\r\n\r\n";
        let mut reply = head.to_vec();
        assert!(body(&reply[..10]).unwrap().is_none());
        reply.extend_from_slice(b"ab");
        assert!(body(&reply).unwrap().is_none());
        reply.extend_from_slice(b"cdEXTRA");
        assert_eq!(body(&reply).unwrap(), Some(&b"abcd"[..]));
        assert!(body(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n").is_err());
        assert!(body(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n").is_err());
    }
}
