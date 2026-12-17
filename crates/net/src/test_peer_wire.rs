//! Wire-level protocol responders and smoltcp interface helpers for `TestPeer`
//! (feature `test-peer`): DNS answers, HTTP byte/trace server, UDP echo,
//! arrival delay queue, and base64 key formatting.

use std::collections::VecDeque;
use std::net::{SocketAddr, UdpSocket};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant as StdInstant};

use smoltcp::iface::{Config as IfaceConfig, Interface, SocketHandle, SocketSet};
use smoltcp::socket::{tcp, udp};
use smoltcp::time::Instant;
use smoltcp::wire::{HardwareAddress, IpAddress, IpCidr, IpListenEndpoint};

use super::{CLIENT_ADDRESS, COUNTRY, HTTP_PORT, LAN_IP, MTU, SERVER_IP};
use crate::wg::locate::IpQueues;

/// One HTTP connection: the request read so far, then the bytes still to send.
#[derive(Default)]
pub(super) struct Http {
    request: Vec<u8>,
    left: Option<usize>,
}

pub(super) fn base64(data: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in data.chunks(3) {
        let b = [c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            out.push(if i <= c.len() {
                char::from(ABC[((n >> (18 - 6 * i)) & 63) as usize])
            } else {
                '='
            });
        }
    }
    out
}

fn dns_answer(q: &[u8], seen: &Mutex<Vec<String>>) -> Option<Vec<u8>> {
    let mut i = 12;
    let mut labels = Vec::new();
    while *q.get(i)? != 0 {
        let len = usize::from(q[i]);
        labels.push(String::from_utf8_lossy(q.get(i + 1..i + 1 + len)?).into_owned());
        i += 1 + len;
    }
    let qtype = u16::from_be_bytes([*q.get(i + 1)?, *q.get(i + 2)?]);
    seen.lock().unwrap().push(format!("dns {}", labels.join(".")));
    let mut r = q[..i + 5].to_vec();
    r[2] |= 0x80;
    r[3] = 0x80;
    r[7] = u8::from(qtype == 1);
    r[8..12].fill(0);
    if qtype == 1 {
        r.extend_from_slice(&[0xC0, 0x0C, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4]);
        let ip = if labels.first().is_some_and(|l| l == "lan") {
            LAN_IP
        } else {
            SERVER_IP
        };
        r.extend_from_slice(&ip.octets());
    }
    Some(r)
}

pub(super) fn http(sock: &mut tcp::Socket<'_>, state: &mut Http, seen: &Mutex<Vec<String>>) {
    if state.left.is_none() && sock.can_recv() {
        let _ = sock.recv(|b| {
            state.request.extend_from_slice(b);
            (b.len(), ())
        });
        if let Some(end) = state.request.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&state.request[..end]).into_owned();
            let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
            seen.lock().unwrap().push(format!("http {path}"));
            if path == crate::locate::ECHO.path {
                // The address-service's page, as Cloudflare's reads.
                let body = format!("h=cloudflare.com\nip={CLIENT_ADDRESS}\nloc={COUNTRY}\n");
                let page = format!("HTTP/1.0 200 OK\r\nContent-Type: text/plain\r\n\r\n{body}");
                sock.send_slice(page.as_bytes()).unwrap();
                state.left = Some(0);
                return;
            }
            let n: usize = path
                .strip_prefix("/bytes/")
                .and_then(|n| n.parse().ok())
                .unwrap_or(2);
            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {n}\r\nConnection: close\r\n\r\n");
            sock.send_slice(head.as_bytes()).unwrap();
            state.left = Some(n);
        }
    }
    if let Some(left) = state.left.as_mut() {
        while *left > 0 && sock.can_send() {
            let chunk = vec![b'x'; (*left).min(64 * 1024)];
            match sock.send_slice(&chunk) {
                Ok(0) | Err(_) => break,
                Ok(sent) => *left -= sent,
            }
        }
        if *left == 0 {
            sock.close();
        }
    }
}

pub(super) fn listen(sock: &mut tcp::Socket<'_>) {
    sock.listen(IpListenEndpoint {
        addr: None,
        port: HTTP_PORT,
    })
    .unwrap();
}

/// DNS and UDP echo, answered from the address they were sent to.
pub(super) fn answer_udp(
    sockets: &mut SocketSet<'_>,
    dns: SocketHandle,
    echo: SocketHandle,
    seen: &Mutex<Vec<String>>,
) {
    let s = sockets.get_mut::<udp::Socket>(dns);
    while let Ok((q, meta)) = s.recv() {
        let q = q.to_vec();
        if let Some(a) = dns_answer(&q, seen) {
            let _ = s.send_slice(&a, meta);
        }
    }
    let s = sockets.get_mut::<udp::Socket>(echo);
    while let Ok((d, meta)) = s.recv() {
        let d = d.to_vec();
        seen.lock().unwrap().push(format!("udp {}", d.len()));
        let _ = s.send_slice(&d, meta);
    }
}

pub(super) type Arrivals = VecDeque<(StdInstant, Vec<u8>, SocketAddr)>;

/// Reads what came in, to be handled after the latency (dropped while dark);
/// whether anything came.
pub(super) fn take_arrivals(
    socket: &UdpSocket,
    rx: &mut [u8],
    dark: &AtomicBool,
    latency_ms: &AtomicU64,
    arriving: &mut Arrivals,
) -> bool {
    let mut any = false;
    while let Ok((n, from)) = socket.recv_from(rx) {
        any = true;
        if !dark.load(Ordering::Relaxed) {
            let due = StdInstant::now() + Duration::from_millis(latency_ms.load(Ordering::Relaxed));
            arriving.push_back((due, rx[..n].to_vec(), from));
        }
    }
    any
}

pub(super) fn make_iface() -> (IpQueues, Interface) {
    let mut dev = IpQueues::new(MTU);
    let mut iface = Interface::new(IfaceConfig::new(HardwareAddress::Ip), &mut dev, Instant::now());
    iface.update_ip_addrs(|a| {
        a.push(IpCidr::new(IpAddress::Ipv4(SERVER_IP), 32)).unwrap();
    });
    iface.set_any_ip(true);
    iface.routes_mut().add_default_ipv4_route(SERVER_IP).unwrap();
    (dev, iface)
}
