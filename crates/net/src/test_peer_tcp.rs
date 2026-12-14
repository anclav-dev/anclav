//! In-tunnel TCP port forwarding for `TestPeer` (feature `test-peer`): bridges
//! smoltcp TCP sockets listening on `listen_port` inside the WireGuard tunnel
//! to `127.0.0.1:<forward_to>` on the host loopback (e.g. a test `sshd`).

use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpStream};
use std::sync::Mutex;

use smoltcp::iface::{SocketHandle, SocketSet};
use smoltcp::socket::tcp;
use smoltcp::wire::IpListenEndpoint;

const FORWARD_SOCKETS: usize = 4;
const TCP_BUF: usize = 64 * 1024;
const COPY_CHUNK: usize = 16 * 1024;

struct Slot {
    handle: SocketHandle,
    upstream: Option<TcpStream>,
    to_tunnel: Vec<u8>,
    to_tunnel_at: usize,
    to_host: Vec<u8>,
    to_host_at: usize,
    host_eof: bool,
    tunnel_eof: bool,
}

impl Slot {
    fn new(handle: SocketHandle) -> Self {
        Self {
            handle,
            upstream: None,
            to_tunnel: Vec::new(),
            to_tunnel_at: 0,
            to_host: Vec::new(),
            to_host_at: 0,
            host_eof: false,
            tunnel_eof: false,
        }
    }

    fn reset(&mut self) {
        self.upstream = None;
        self.to_tunnel.clear();
        self.to_tunnel_at = 0;
        self.to_host.clear();
        self.to_host_at = 0;
        self.host_eof = false;
        self.tunnel_eof = false;
    }
}

pub(super) struct TcpForwarder {
    listen_port: u16,
    forward_to: u16,
    slots: Vec<Slot>,
}

impl TcpForwarder {
    pub(super) fn new(listen_port: u16, forward_to: u16, sockets: &mut SocketSet<'_>) -> Self {
        let slots = (0..FORWARD_SOCKETS)
            .map(|_| {
                let mut s = tcp::Socket::new(
                    tcp::SocketBuffer::new(vec![0; TCP_BUF]),
                    tcp::SocketBuffer::new(vec![0; TCP_BUF]),
                );
                let _ = s.listen(IpListenEndpoint {
                    addr: None,
                    port: listen_port,
                });
                Slot::new(sockets.add(s))
            })
            .collect();
        Self {
            listen_port,
            forward_to,
            slots,
        }
    }

    /// Pumps bytes in both directions for all active slots; returns `true` if
    /// any bytes moved or a new connection was accepted.
    pub(super) fn poll(&mut self, sockets: &mut SocketSet<'_>, seen: &Mutex<Vec<String>>) -> bool {
        let mut active = false;
        let mut buf = [0u8; COPY_CHUNK];
        for slot in &mut self.slots {
            let sock = sockets.get_mut::<tcp::Socket>(slot.handle);
            if sock.state() == tcp::State::Closed {
                slot.reset();
                let _ = sock.listen(IpListenEndpoint {
                    addr: None,
                    port: self.listen_port,
                });
                continue;
            }
            if slot.upstream.is_none() && sock.state() == tcp::State::Established {
                if let Ok(stream) = TcpStream::connect((Ipv4Addr::LOCALHOST, self.forward_to)) {
                    let _ = stream.set_nonblocking(true);
                    let _ = stream.set_nodelay(true);
                    if let Ok(mut log) = seen.lock() {
                        log.push(format!("tcp {}", self.listen_port));
                    }
                    slot.upstream = Some(stream);
                    active = true;
                } else {
                    sock.abort();
                    continue;
                }
            }
            if pump_tunnel_to_host(sock, slot) {
                active = true;
            }
            if pump_host_to_tunnel(sock, slot, &mut buf) {
                active = true;
            }
        }
        active
    }
}

fn pump_tunnel_to_host(sock: &mut tcp::Socket<'_>, slot: &mut Slot) -> bool {
    let mut moved = false;
    if slot.to_host_at == slot.to_host.len() && sock.can_recv() {
        let chunk = sock.recv(|b| {
            let n = b.len().min(COPY_CHUNK);
            (n, b[..n].to_vec())
        });
        if let Ok(data) = chunk
            && !data.is_empty()
        {
            slot.to_host = data;
            slot.to_host_at = 0;
            moved = true;
        }
    }
    let mut broken = false;
    if let Some(stream) = slot.upstream.as_mut() {
        while slot.to_host_at < slot.to_host.len() {
            match stream.write(&slot.to_host[slot.to_host_at..]) {
                Ok(0) => break,
                Ok(n) => {
                    slot.to_host_at += n;
                    moved = true;
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(_) => {
                    broken = true;
                    break;
                }
            }
        }
        if slot.to_host_at == slot.to_host.len() {
            slot.to_host.clear();
            slot.to_host_at = 0;
            if !broken && !slot.tunnel_eof && !sock.may_recv() && sock.recv_queue() == 0 {
                slot.tunnel_eof = true;
                let _ = stream.shutdown(Shutdown::Write);
            }
        }
    }
    if broken {
        slot.upstream = None;
        sock.abort();
    }
    moved
}

fn pump_host_to_tunnel(sock: &mut tcp::Socket<'_>, slot: &mut Slot, buf: &mut [u8]) -> bool {
    let mut moved = false;
    if slot.to_tunnel_at == slot.to_tunnel.len()
        && !slot.host_eof
        && sock.can_send()
        && let Some(stream) = slot.upstream.as_mut()
    {
        match stream.read(buf) {
            Ok(0) => slot.host_eof = true,
            Ok(n) => {
                slot.to_tunnel.extend_from_slice(&buf[..n]);
                slot.to_tunnel_at = 0;
                moved = true;
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => {}
            Err(_) => slot.host_eof = true,
        }
    }
    while slot.to_tunnel_at < slot.to_tunnel.len() && sock.can_send() {
        match sock.send_slice(&slot.to_tunnel[slot.to_tunnel_at..]) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                slot.to_tunnel_at += n;
                moved = true;
            }
        }
    }
    if slot.to_tunnel_at == slot.to_tunnel.len() {
        slot.to_tunnel.clear();
        slot.to_tunnel_at = 0;
        if slot.host_eof {
            sock.close();
        }
    }
    moved
}
