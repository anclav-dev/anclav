//! The location services and public DNS-over-HTTPS resolvers the machine's
//! network asks through its exit, served on this computer's loopback for the VM
//! tests: one HTTPS server for all their names, so a test's proxy can send them
//! there. Built only with the `test-peer` feature.

use std::net::Ipv4Addr;
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

/// The address every name resolves to here.
pub const NAME_ADDRESS: Ipv4Addr = Ipv4Addr::new(198, 51, 100, 8);
/// The address the exit is said to have, and its country.
pub const EXIT_ADDRESS: Ipv4Addr = Ipv4Addr::new(198, 51, 100, 7);
pub const EXIT_COUNTRY: &str = "DE";
/// The names served.
pub const NAMES: [&str; 5] = [
    "ipinfo.io",
    "api.country.is",
    "cloudflare.com",
    "cloudflare-dns.com",
    "dns.google",
];
/// The addresses the resolvers (and Cloudflare's trace) are reached by.
pub const ADDRESSES: [Ipv4Addr; 2] = [Ipv4Addr::new(1, 1, 1, 1), Ipv4Addr::new(8, 8, 8, 8)];

/// Starts the server for the process's life: its port and its certificate (PEM).
pub fn start() -> std::io::Result<(u16, String)> {
    super::provider::serve(&NAMES, Arc::new(answer), true)
}

/// A resolver's answer for `/dns-query`, Cloudflare's trace for its path, and
/// the JSON of the other location services for anything else.
fn answer(request: &[u8]) -> Vec<u8> {
    let head = String::from_utf8_lossy(request);
    let path = head.split_whitespace().nth(1).unwrap_or("/");
    if let Some(query) = path.strip_prefix("/dns-query?dns=") {
        let body = URL_SAFE_NO_PAD
            .decode(query)
            .ok()
            .and_then(|q| dns_answer(&q))
            .unwrap_or_default();
        return page("application/dns-message", &body);
    }
    if path.starts_with("/cdn-cgi/trace") {
        let trace = format!("h=cloudflare.com\nip={EXIT_ADDRESS}\nloc={EXIT_COUNTRY}\n");
        return page("text/plain", trace.as_bytes());
    }
    let json = format!(r#"{{"ip":"{EXIT_ADDRESS}","country":"{EXIT_COUNTRY}"}}"#);
    page("application/json", json.as_bytes())
}

fn page(kind: &str, body: &[u8]) -> Vec<u8> {
    let mut page = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    page.extend_from_slice(body);
    page
}

/// The answer to the DNS message `query`: [`NAME_ADDRESS`] for an A question,
/// no address for any other.
fn dns_answer(query: &[u8]) -> Option<Vec<u8>> {
    // The question: the name's labels up to the root's, then its type and class.
    let mut at = 12;
    while *query.get(at)? != 0 {
        at += 1 + usize::from(*query.get(at)?);
    }
    let qtype = u16::from_be_bytes([*query.get(at + 1)?, *query.get(at + 2)?]);
    let a = qtype == 1;
    let mut msg = query.get(..2)?.to_vec();
    msg.extend_from_slice(&[0x81, 0x80, 0, 1, 0, u8::from(a), 0, 0, 0, 0]);
    msg.extend_from_slice(query.get(12..at + 5)?);
    if a {
        msg.extend_from_slice(&[0xC0, 0x0C, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4]);
        msg.extend_from_slice(&NAME_ADDRESS.octets());
    }
    Some(msg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entry::dns_wire;

    #[test]
    fn every_name_resolves_to_the_one_address_and_has_no_ipv6_one() {
        let a = dns_wire::encode_query(7, "models.example", dns_wire::TYPE_A).unwrap();
        let got = dns_answer(&a).unwrap();
        assert_eq!(
            dns_wire::parse_a_answers(&got, 7, "models.example"),
            Some(vec![NAME_ADDRESS])
        );
        let aaaa = dns_wire::encode_query(8, "models.example", dns_wire::TYPE_AAAA).unwrap();
        let got = dns_answer(&aaaa).unwrap();
        assert_eq!(
            dns_wire::parse_aaaa_answers(&got, 8, "models.example"),
            Some(vec![])
        );
    }
}
