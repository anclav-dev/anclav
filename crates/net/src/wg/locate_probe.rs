//! Single-provider HTTPS exit-location probe inside a WireGuard tunnel:
//! resolves the provider's hostname over UDP/53 to the tunnel's own DNS server,
//! opens TCP/443 on smoltcp, and runs TLS 1.3/1.2 (`rustls::ClientConnection`)
//! with strict SNI and Mozilla root certificate verification (never port 80).

use std::io::{Cursor, ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::time::{Duration, Instant as StdInstant};

use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection};
use smoltcp::iface::{Interface, SocketHandle, SocketSet};
use smoltcp::socket::{tcp, udp};
use smoltcp::wire::{IpAddress, IpEndpoint};

use crate::Why;
use crate::entry::dns_wire::{encode_a_query, parse_a_response};
use crate::locate::{
    ANSWER_MAX, Echo, Location, NotFound, PROVIDER_TIMEOUT, TLS_PORT, answer_for, request_for_host,
};
use crate::wg::nat::{Headers, TCP, UDP};

const DNS_PORT: u16 = 53;
const DNS_RETRY: Duration = Duration::from_millis(500);
const DNS_TIMEOUT: Duration = Duration::from_secs(4);
const DNS_QUEUE: usize = 4;
const DNS_BUFFER: usize = 2048;
/// 32 KiB per direction holds full TLS 1.3/1.2 certificate chains cleanly.
const TCP_BUFFER: usize = 32 * 1024;
const READ_CHUNK: usize = 4096;

/// Ports and DNS transaction ID reserved for one probe (all above guest ephemeral range).
#[derive(Debug, Clone, Copy)]
pub(super) struct ProbeIds {
    pub dns_port: u16,
    pub tcp_port: u16,
    pub tx_id: u16,
}

struct DnsState {
    socket: SocketHandle,
    port: u16,
    tx_id: u16,
    query: Vec<u8>,
    sent_at: StdInstant,
    deadline: StdInstant,
    tcp_port: u16,
}

struct TlsState {
    socket: SocketHandle,
    port: u16,
    target_ip: Ipv4Addr,
    host_header: String,
    conn: Box<ClientConnection>,
    tls_out: Vec<u8>,
    tls_out_at: usize,
    asked: bool,
    answer: Vec<u8>,
    deadline: StdInstant,
}

enum Stage {
    Dns(DnsState),
    Tls(TlsState),
    Done,
}

pub(super) struct TlsProbe {
    pub echo: Echo,
    pub retried: bool,
    dns: Ipv4Addr,
    tls: Arc<ClientConfig>,
    stage: Stage,
}

impl TlsProbe {
    /// Starts an HTTPS probe for `echo`, resolving `echo.host` via `dns:53`
    /// inside the tunnel first. Never uses plaintext port 80.
    #[expect(clippy::too_many_arguments, reason = "internal probe constructor")]
    pub(super) fn start(
        iface: &mut Interface,
        sockets: &mut SocketSet<'static>,
        echo: Echo,
        dns: Ipv4Addr,
        tls: Arc<ClientConfig>,
        ids: ProbeIds,
        retried: bool,
        now: StdInstant,
    ) -> Result<Self, NotFound> {
        let mut probe = Self {
            echo,
            retried,
            dns,
            tls,
            stage: Stage::Done,
        };
        if dns == Ipv4Addr::UNSPECIFIED {
            probe.open_tls_ip(iface, sockets, ids.tcp_port, now)?;
            return Ok(probe);
        }
        let Some(query) = encode_a_query(ids.tx_id, echo.host) else {
            return Err(NotFound {
                why: Why::ResolveFailed,
                detail: format!("invalid echo hostname {}", echo.host),
            });
        };
        let buf = || udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; DNS_QUEUE], vec![0; DNS_BUFFER]);
        let mut sock = udp::Socket::new(buf(), buf());
        if sock.bind(ids.dns_port).is_err() {
            return Err(Why::Unreachable.into());
        }
        let _ = sock.send_slice(&query, IpEndpoint::new(IpAddress::Ipv4(dns), DNS_PORT));
        probe.stage = Stage::Dns(DnsState {
            socket: sockets.add(sock),
            port: ids.dns_port,
            tx_id: ids.tx_id,
            query,
            sent_at: now,
            deadline: now + DNS_TIMEOUT,
            tcp_port: ids.tcp_port,
        });
        Ok(probe)
    }

    /// Strictly matches UDP/53 (tunnel DNS) or TCP/443 (HTTPS) — never port 80.
    pub(super) fn takes(&self, h: &Headers) -> bool {
        match &self.stage {
            Stage::Dns(d) => h.proto == UDP && h.src == self.dns && h.ports == Some((DNS_PORT, d.port)),
            Stage::Tls(t) => h.proto == TCP && h.src == t.target_ip && h.ports == Some((TLS_PORT, t.port)),
            Stage::Done => false,
        }
    }

    pub(super) fn abort(&mut self, sockets: &mut SocketSet<'static>) {
        match std::mem::replace(&mut self.stage, Stage::Done) {
            Stage::Dns(d) => {
                sockets.remove(d.socket);
            }
            Stage::Tls(t) => {
                sockets.get_mut::<tcp::Socket>(t.socket).abort();
                sockets.remove(t.socket);
            }
            Stage::Done => {}
        }
    }

    pub(super) fn poll(
        &mut self,
        iface: &mut Interface,
        sockets: &mut SocketSet<'static>,
        now: StdInstant,
    ) -> Option<Location> {
        match &mut self.stage {
            Stage::Dns(_) => self.poll_dns(iface, sockets, now),
            Stage::Tls(_) => self.poll_tls(sockets, now),
            Stage::Done => None,
        }
    }

    fn poll_dns(
        &mut self,
        iface: &mut Interface,
        sockets: &mut SocketSet<'static>,
        now: StdInstant,
    ) -> Option<Location> {
        let Stage::Dns(d) = &mut self.stage else {
            return None;
        };
        let expected = IpEndpoint::new(IpAddress::Ipv4(self.dns), DNS_PORT);
        let mut resolved = None;
        {
            let sock = sockets.get_mut::<udp::Socket>(d.socket);
            while let Ok((data, meta)) = sock.recv() {
                if meta.endpoint == expected
                    && let Some(ip) = parse_a_response(data, d.tx_id, self.echo.host)
                {
                    resolved = Some(ip);
                    break;
                }
            }
            if resolved.is_none() && now.duration_since(d.sent_at) >= DNS_RETRY {
                let _ = sock.send_slice(&d.query, expected);
                d.sent_at = now;
            }
        }
        let timed_out = resolved.is_none() && now >= d.deadline;
        if resolved.is_none() && !timed_out {
            return None;
        }
        let (sock_handle, tcp_port) = (d.socket, d.tcp_port);
        sockets.remove(sock_handle);
        self.stage = Stage::Done;
        if let Some(ip) = resolved {
            let name = ServerName::try_from(self.echo.host).map_err(|e| NotFound {
                why: Why::EchoUntrusted,
                detail: format!("{}: {e}", self.echo.host),
            });
            return match name {
                Ok(n) => self
                    .open_tls(iface, sockets, ip, tcp_port, n.to_owned(), self.echo.host, now)
                    .err()
                    .map(Err),
                Err(nf) => Some(Err(nf)),
            };
        }
        if self.echo.addr != Ipv4Addr::UNSPECIFIED {
            return self.open_tls_ip(iface, sockets, tcp_port, now).err().map(Err);
        }
        Some(Err(NotFound {
            why: Why::TimedOut,
            detail: format!("DNS for {} inside tunnel timed out", self.echo.host),
        }))
    }

    /// Fallback for providers with a known IPv4 SAN (e.g. `1.1.1.1:443`) when
    /// tunnel DNS fails: still strict TLS 1.3/1.2 with IP-SAN verification.
    fn open_tls_ip(
        &mut self,
        iface: &mut Interface,
        sockets: &mut SocketSet<'static>,
        tcp_port: u16,
        now: StdInstant,
    ) -> Result<(), NotFound> {
        if self.echo.addr == Ipv4Addr::UNSPECIFIED {
            return Err(NotFound {
                why: Why::ResolveFailed,
                detail: format!("no address for {}", self.echo.host),
            });
        }
        let name = ServerName::IpAddress(IpAddr::V4(self.echo.addr).into());
        let host = self.echo.addr.to_string();
        self.open_tls(iface, sockets, self.echo.addr, tcp_port, name, &host, now)
    }

    #[expect(clippy::too_many_arguments, reason = "internal TLS socket constructor")]
    fn open_tls(
        &mut self,
        iface: &mut Interface,
        sockets: &mut SocketSet<'static>,
        target_ip: Ipv4Addr,
        tcp_port: u16,
        server_name: ServerName<'static>,
        host_header: &str,
        now: StdInstant,
    ) -> Result<(), NotFound> {
        let conn = ClientConnection::new(Arc::clone(&self.tls), server_name).map_err(|e| NotFound {
            why: Why::EchoUntrusted,
            detail: format!("TLS setup for {}:443: {e}", self.echo.host),
        })?;
        let mut sock = tcp::Socket::new(
            tcp::SocketBuffer::new(vec![0; TCP_BUFFER]),
            tcp::SocketBuffer::new(vec![0; TCP_BUFFER]),
        );
        if sock
            .connect(iface.context(), (IpAddress::Ipv4(target_ip), TLS_PORT), tcp_port)
            .is_err()
        {
            return Err(Why::Unreachable.into());
        }
        self.stage = Stage::Tls(TlsState {
            socket: sockets.add(sock),
            port: tcp_port,
            target_ip,
            host_header: host_header.to_owned(),
            conn: Box::new(conn),
            tls_out: Vec::new(),
            tls_out_at: 0,
            asked: false,
            answer: Vec::new(),
            deadline: now + PROVIDER_TIMEOUT,
        });
        Ok(())
    }

    fn poll_tls(&mut self, sockets: &mut SocketSet<'static>, now: StdInstant) -> Option<Location> {
        let Stage::Tls(t) = &mut self.stage else {
            return None;
        };
        let sock_handle = t.socket;
        let sock = sockets.get_mut::<tcp::Socket>(sock_handle);
        flush_tls_out(sock, t);
        drain_tls_in(sock, &mut t.conn);
        if let Err(e) = t.conn.process_new_packets() {
            sock.abort();
            sockets.remove(sock_handle);
            self.stage = Stage::Done;
            return Some(Err(NotFound {
                why: Why::EchoUntrusted,
                detail: format!("TLS with {}:443: {e}", self.echo.host),
            }));
        }
        let tls_eof = read_plain(&mut t.conn, &mut t.answer);
        if !t.conn.is_handshaking() && !t.asked {
            let _ = t
                .conn
                .writer()
                .write_all(&request_for_host(&self.echo, &t.host_header));
            t.asked = true;
        }
        flush_tls_out(sock, t);

        let tcp_done =
            sock.state() == tcp::State::Closed || (t.asked && !sock.may_recv() && !sock.can_recv());
        let ended = tls_eof || t.answer.len() >= ANSWER_MAX || tcp_done;
        let late = now >= t.deadline;
        if !(ended || late) {
            return None;
        }
        let body = std::mem::take(&mut t.answer);
        sock.abort();
        sockets.remove(sock_handle);
        self.stage = Stage::Done;
        Some(if ended {
            if body.is_empty() {
                Err(NotFound {
                    why: Why::Unreachable,
                    detail: format!("{}:443 closed without answer", self.echo.host),
                })
            } else {
                answer_for(&body, self.echo.format)
            }
        } else {
            Err(NotFound {
                why: Why::TimedOut,
                detail: format!("{}:443 timed out", self.echo.host),
            })
        })
    }
}

fn drain_tls_in(sock: &mut tcp::Socket<'_>, conn: &mut ClientConnection) {
    while sock.can_recv() && conn.wants_read() {
        let mut consumed = 0usize;
        let got = sock.recv(|b| {
            let mut cur = Cursor::new(b);
            match conn.read_tls(&mut cur) {
                Ok(n) => {
                    consumed = n;
                    (n, Ok(()))
                }
                Err(e) => (0, Err(e)),
            }
        });
        if !matches!(got, Ok(Ok(())) if consumed > 0) {
            break;
        }
    }
}

fn read_plain(conn: &mut ClientConnection, answer: &mut Vec<u8>) -> bool {
    let mut plain = [0u8; READ_CHUNK];
    while answer.len() < ANSWER_MAX {
        match conn.reader().read(&mut plain) {
            Ok(0) => return true,
            Ok(n) => {
                let keep = n.min(ANSWER_MAX.saturating_sub(answer.len()));
                answer.extend_from_slice(&plain[..keep]);
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => break,
            Err(e) if e.kind() == ErrorKind::UnexpectedEof => return true,
            Err(_) => break,
        }
    }
    false
}

fn flush_tls_out(sock: &mut tcp::Socket<'_>, t: &mut TlsState) {
    loop {
        if t.tls_out_at < t.tls_out.len() {
            if !sock.can_send() {
                break;
            }
            match sock.send_slice(&t.tls_out[t.tls_out_at..]) {
                Ok(n) if n > 0 => t.tls_out_at += n,
                _ => break,
            }
        } else {
            t.tls_out.clear();
            t.tls_out_at = 0;
            if !t.conn.wants_write() || !sock.can_send() {
                break;
            }
            if t.conn.write_tls(&mut t.tls_out).unwrap_or(0) == 0 {
                break;
            }
        }
    }
}
