//! Event-loop driver for the userspace WireGuard entry hop: runs `Tunnel`,
//! smoltcp `Interface`, in-tunnel DNS lookups, and TCP streams.

use std::collections::HashMap;
use std::hash::BuildHasher;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::{Duration, Instant as StdInstant};

use smoltcp::iface::{Config as IfaceConfig, Interface, PollResult, SocketHandle, SocketSet};
use smoltcp::socket::tcp;
use smoltcp::time::Instant;
use smoltcp::wire::{HardwareAddress, IpAddress, IpCidr};
use tokio::net::UdpSocket;
use tokio::sync::{Notify, mpsc, oneshot};

use super::super::dns_wire::{self, DnsAsk, DnsLookup};
use super::super::wg_streams::{self, ActiveStream, PendingConnect, ProbeWait, tunnel_down};
use super::{Cmd, tick_interval};
use crate::exit::{ExitError, Host, PROXY_CONNECT_TIMEOUT, Upstream};
use crate::wg::WgConfig;
use crate::wg::locate::IpQueues;
use crate::wg::tunnel::{State as TunnelState, Tunnel};
use crate::why::Why;

const TCP_BUFFER: usize = 64 * 1024;
/// Per-connection TCP SYN timeout inside the tunnel (< OpenSSH's 15 s `ConnectTimeout`).
const TCP_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const TCP_TIMEOUT: smoltcp::time::Duration = smoltcp::time::Duration::from_secs(30);
const TCP_KEEPALIVE: smoltcp::time::Duration = smoltcp::time::Duration::from_secs(15);
const EGRESS_PASSES: usize = 64;
const EPHEMERAL_MIN: u16 = 49_152;
const EPHEMERAL_SPAN: u16 = 16_000;

pub(super) struct Driver {
    cfg: WgConfig,
    tunnel: Tunnel,
    iface: Interface,
    dev: IpQueues,
    sockets: SocketSet<'static>,
    wake: Arc<Notify>,
    next_port: u16,
    next_dns_id: u16,
    pending: HashMap<SocketHandle, PendingConnect>,
    active: HashMap<SocketHandle, ActiveStream>,
    lookups: Vec<DnsLookup>,
    probes: Vec<ProbeWait>,
}

async fn socket_readable(sock: Option<Arc<UdpSocket>>) -> std::io::Result<()> {
    match sock {
        Some(s) => s.readable().await,
        None => std::future::pending().await,
    }
}

impl Driver {
    pub(super) fn new(cfg: WgConfig) -> Self {
        let mut dev = IpQueues::new(usize::from(cfg.mtu()));
        let mut ic = IfaceConfig::new(HardwareAddress::Ip);
        ic.random_seed = std::collections::hash_map::RandomState::new().hash_one(std::process::id());
        let mut iface = Interface::new(ic, &mut dev, Instant::now());
        iface.update_ip_addrs(|a| {
            let _ = a.push(IpCidr::new(IpAddress::Ipv4(cfg.address()), 32));
        });
        let _ = iface.routes_mut().add_default_ipv4_route(cfg.address());
        let tunnel = Tunnel::new(&cfg);
        Self {
            cfg,
            tunnel,
            iface,
            dev,
            sockets: SocketSet::new(Vec::new()),
            wake: Arc::new(Notify::new()),
            next_port: 0,
            next_dns_id: 1,
            pending: HashMap::new(),
            active: HashMap::new(),
            lookups: Vec::new(),
            probes: Vec::new(),
        }
    }

    fn port_in_use(&self, port: u16) -> bool {
        self.sockets.iter().any(|(_, s)| match s {
            smoltcp::socket::Socket::Tcp(t) => t.local_endpoint().is_some_and(|e| e.port == port),
            smoltcp::socket::Socket::Udp(u) => u.endpoint().port == port,
        })
    }

    fn alloc_port(&mut self) -> u16 {
        for _ in 0..EPHEMERAL_SPAN {
            let port = EPHEMERAL_MIN + (self.next_port % EPHEMERAL_SPAN);
            self.next_port = self.next_port.wrapping_add(1);
            if !self.port_in_use(port) {
                return port;
            }
        }
        let port = EPHEMERAL_MIN + (self.next_port % EPHEMERAL_SPAN);
        self.next_port = self.next_port.wrapping_add(1);
        port
    }

    fn has_work(&self) -> bool {
        !self.active.is_empty()
            || !self.pending.is_empty()
            || !self.lookups.is_empty()
            || !self.probes.is_empty()
    }

    pub(super) async fn run(mut self, mut rx: mpsc::UnboundedReceiver<Cmd>) {
        self.tunnel.attach();
        let mut rx_open = true;
        loop {
            if !rx_open && !self.has_work() {
                return;
            }
            let tick = tick_interval(&self.tunnel.state(StdInstant::now()), self.has_work());
            let delay = self
                .iface
                .poll_delay(Instant::now(), &self.sockets)
                .map_or(tick, |d| Duration::from(d).min(tick));
            tokio::select! {
                cmd = rx.recv(), if rx_open => match cmd {
                    Some(c) => self.handle(c),
                    None => rx_open = false,
                },
                () = self.wake.notified() => {}
                () = tokio::time::sleep(delay) => {}
                _ = socket_readable(self.tunnel.socket()) => {}
            }
            if rx_open {
                loop {
                    match rx.try_recv() {
                        Ok(cmd) => self.handle(cmd),
                        Err(mpsc::error::TryRecvError::Empty) => break,
                        Err(mpsc::error::TryRecvError::Disconnected) => {
                            rx_open = false;
                            break;
                        }
                    }
                }
            }
            if !rx_open && !self.has_work() {
                return;
            }
            self.step();
        }
    }

    fn handle(&mut self, cmd: Cmd) {
        let now = StdInstant::now();
        match cmd {
            Cmd::Probe { reply } => match self.tunnel.state(now) {
                TunnelState::Up => {
                    let _ = reply.send(Ok(()));
                }
                TunnelState::Down { text, .. } => {
                    self.tunnel.wants_out(now);
                    let _ = reply.send(Err(tunnel_down(text)));
                }
                TunnelState::Connecting | TunnelState::Idle => {
                    self.tunnel.wants_out(now);
                    self.probes.push(ProbeWait {
                        reply,
                        deadline: now + PROXY_CONNECT_TIMEOUT,
                    });
                }
            },
            Cmd::Connect { target, guest, reply } => {
                if let TunnelState::Down { text, .. } = self.tunnel.state(now) {
                    self.tunnel.wants_out(now);
                    let _ = reply.send(Err(tunnel_down(text)));
                    return;
                }
                match target.host {
                    Host::Ip(ip) => self.open_tcp(ip, (target.port, guest), reply, now),
                    Host::Name(name) => match name.parse::<Ipv4Addr>() {
                        Ok(ip) => self.open_tcp(ip, (target.port, guest), reply, now),
                        Err(_) => self.start_dns(&name, (target.port, guest), reply, now),
                    },
                }
            }
        }
    }

    fn start_dns(
        &mut self,
        name: &str,
        (port, guest): (u16, bool),
        reply: oneshot::Sender<Result<Upstream, ExitError>>,
        now: StdInstant,
    ) {
        let tx_id = self.next_dns_id;
        self.next_dns_id = self.next_dns_id.wrapping_add(1).max(1);
        let local_port = self.alloc_port();
        if let Some(lookup) = DnsLookup::start(
            &mut self.sockets,
            DnsAsk {
                dns_server: self.cfg.dns()[0],
                local_port,
                tx_id,
                name,
                port,
                guest,
                reply,
                now,
            },
        ) {
            self.lookups.push(lookup);
        }
    }

    fn open_tcp(
        &mut self,
        ip: Ipv4Addr,
        (port, guest): (u16, bool),
        reply: oneshot::Sender<Result<Upstream, ExitError>>,
        now: StdInstant,
    ) {
        if guest && let Some(why) = crate::policy::check_v4(ip) {
            let _ = reply.send(Err(ExitError::Refused(Why::Policy(why))));
            return;
        }
        if !self.cfg.allows(ip) {
            let _ = reply.send(Err(ExitError::EntryDown {
                why: Why::EntryTunnelDown,
                detail: Some("target address is outside tunnel AllowedIPs".into()),
            }));
            return;
        }
        let mut sock = tcp::Socket::new(
            tcp::SocketBuffer::new(vec![0u8; TCP_BUFFER]),
            tcp::SocketBuffer::new(vec![0u8; TCP_BUFFER]),
        );
        sock.set_nagle_enabled(false);
        sock.set_timeout(Some(TCP_TIMEOUT));
        sock.set_keep_alive(Some(TCP_KEEPALIVE));
        let local_port = self.alloc_port();
        if sock
            .connect(self.iface.context(), (IpAddress::Ipv4(ip), port), local_port)
            .is_err()
        {
            let _ = reply.send(Err(ExitError::entry_down(Why::EntryTunnelDown)));
            return;
        }
        let handle = self.sockets.add(sock);
        self.pending.insert(
            handle,
            PendingConnect {
                reply,
                deadline: now + TCP_CONNECT_TIMEOUT,
            },
        );
    }

    fn step(&mut self) {
        let now = StdInstant::now();
        let (cfg, dev_rx) = (&self.cfg, &mut self.dev.rx);
        self.tunnel.receive(|pkt| {
            // WireGuard cryptokey routing: drop packets whose source IP is
            // outside the tunnel's AllowedIPs (matching `wg::path`).
            if crate::wg::nat::headers(pkt).is_some_and(|h| cfg.allows(h.src)) {
                dev_rx.push_back(pkt.to_vec());
            }
        });
        self.tunnel.tick(now);
        self.iface.poll(Instant::now(), &mut self.dev, &mut self.sockets);
        let state = self.tunnel.state(now);
        let down = match &state {
            TunnelState::Down { text, .. } => Some(text.as_str()),
            _ => None,
        };
        wg_streams::poll_probes(&mut self.probes, &state, now);
        let resolved =
            dns_wire::poll_lookups(&mut self.lookups, &mut self.sockets, self.cfg.dns()[0], down, now);
        for (ip, port, reply) in resolved {
            self.open_tcp(ip, port, reply, now);
        }
        wg_streams::poll_pending(
            &mut self.pending,
            &mut self.active,
            &mut self.sockets,
            &self.wake,
            down,
            now,
        );
        wg_streams::poll_active(&mut self.active, &mut self.sockets, down);
        for _ in 0..EGRESS_PASSES {
            if self
                .iface
                .poll_egress(Instant::now(), &mut self.dev, &mut self.sockets)
                == PollResult::None
            {
                break;
            }
        }
        for pkt in self.dev.tx.drain(..) {
            self.tunnel.send(&pkt, now);
        }
    }
}

#[cfg(test)]
#[path = "wg_driver_tests.rs"]
mod tests;
