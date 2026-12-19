//! The gateway the guest talks to: smoltcp answering as 10.0.2.2 (and 10.0.2.3 for
//! DNS), accepting the guest's TCP connections to any address and carrying each
//! through the exit, refusing what the policy forbids.
//!
//! A new connection's SYN is held until the exit has connected. Only then does a
//! socket listen on exactly that destination and the SYN reach it, so the guest sees
//! the outcome the way it would on a real network: a handshake, or a reset.

use std::hash::BuildHasher;
use std::io;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;

use smoltcp::iface::{Config as IfaceConfig, Interface, PollResult, SocketHandle, SocketSet};
use smoltcp::socket::{tcp, udp};
use smoltcp::time::Instant;
use smoltcp::wire::{EthernetAddress, HardwareAddress, IpAddress, IpCidr};
use tokio::net::UdpSocket;
use tokio::sync::{Notify, mpsc};

use crate::Config;
use crate::block::Blocklist;
use crate::conn::{Fate, Opened};
use crate::device::{Queues, encode};
use crate::entry::EntryRuntime;
use crate::exit::{Exit, ExitError};
use crate::fakeip::FakeIps;
use crate::flows::Flows;
use crate::frame::{DNS_PORT, Filter, Flow, Inbound};
use crate::guard::Guard;
use crate::health::{ExitHealth, ExitReport, Probe};
use crate::local::LocalRoutes;
use crate::locate::{Echo, NotFound, Verified};
use crate::log::{ConnLog, Entry, LogFlush};
use crate::pin::PinGuard;
use crate::resolver;
use crate::wg::{PacketPath, Verdict};

/// Each direction of a guest connection buffers this much inside the stack.
const TCP_BUFFER: usize = 128 * 1024;
/// A guest that stops acknowledging for this long is gone.
const TCP_TIMEOUT: Duration = Duration::from_secs(120);
const DNS_QUEUE: usize = 64;
const DNS_BUFFER: usize = 64 * 1024;
/// Bounds one flush; a 128 KiB window is about 90 segments.
const MAX_EGRESS_PASSES: usize = 4096;
/// How long the loop sleeps when nothing is due: with connections open it looks at
/// their deadlines (handshake, idle) this often.
const IDLE_EMPTY: Duration = Duration::from_secs(60);
const IDLE_BUSY: Duration = Duration::from_secs(1);
/// How often a tunnel's timers (handshake retries, keepalives) are looked at.
const TUNNEL_TICK: Duration = Duration::from_millis(250);

#[path = "stack_open.rs"]
mod open;

/// QEMU's user network gives its gateway the MAC 52:55 followed by its IPv4 address.
fn gateway_mac(gateway: Ipv4Addr) -> EthernetAddress {
    let o = gateway.octets();
    EthernetAddress([0x52, 0x55, o[0], o[1], o[2], o[3]])
}

/// A seed for the stack's sequence numbers; std's hasher keys are random per process.
fn random_seed() -> u64 {
    std::collections::hash_map::RandomState::new().hash_one(std::process::id())
}

pub struct Stack {
    iface: Interface,
    dev: Queues,
    sockets: SocketSet<'static>,
    /// The resolver's socket. Behind a packet exit, whose DNS goes through the
    /// tunnel, it only gets the queries for blocked names, to refuse them (as from
    /// whichever resolver the guest asked).
    dns: SocketHandle,
    blocked: Arc<Blocklist>,
    /// Servers on the host's side the profile opened (ADR 0016), at the gateway.
    local: LocalRoutes,
    /// For a packet exit (WireGuard): the guest's packets go through it as they are.
    packets: Option<PacketPath>,
    filter: Filter,
    fake: FakeIps,
    exit: Arc<Exit>,
    entry: Arc<EntryRuntime>,
    /// Where the guest's connections may end up (ADR 0035).
    guard: Guard,
    exit_label: String,
    /// How the last connection through a stream exit went: whether the exit itself
    /// works, for the machine's status. None before the first.
    exit_works: ExitHealth,
    /// Fail-closed exit IP / country lock.
    pin: PinGuard,
    log: ConnLog,
    flows: Flows,
    opened_tx: mpsc::UnboundedSender<(Flow, Opened)>,
    wake: Arc<Notify>,
    /// The agents' request journal (ADR 0025), when it is on.
    journal: Option<Arc<crate::intercept::Journal>>,
}

/// smoltcp's interface has no `Debug`; the counts say what matters.
impl std::fmt::Debug for Stack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Stack")
            .field("exit", &self.exit_label)
            .field("live", &self.flows.live.len())
            .field("pending", &self.flows.pending.len())
            .finish_non_exhaustive()
    }
}

impl Stack {
    pub fn new(
        cfg: &Config,
        opened_tx: mpsc::UnboundedSender<(Flow, Opened)>,
        wake: Arc<Notify>,
    ) -> io::Result<Self> {
        let mut dev = Queues::default();
        let mut ic = IfaceConfig::new(HardwareAddress::Ethernet(gateway_mac(cfg.gateway)));
        ic.random_seed = random_seed();
        let mut iface = Interface::new(ic, &mut dev, Instant::now());
        iface.update_ip_addrs(|addrs| {
            for ip in [cfg.gateway, cfg.dns] {
                let _ = addrs.push(IpCidr::new(IpAddress::Ipv4(ip), cfg.prefix_len));
            }
        });
        // Accept packets for every address routed through ourselves: all of them.
        iface.set_any_ip(true);
        iface
            .routes_mut()
            .add_default_ipv4_route(cfg.gateway)
            .map_err(|_| io::Error::other("route table full"))?;

        let mut sockets = SocketSet::new(Vec::new());
        let filter = Filter {
            guest_mac: cfg.guest_mac,
            guest: cfg.guest,
            gateway: cfg.gateway,
            dns: cfg.dns,
        };
        let blocked = Arc::new(Blocklist::new(&cfg.blocked));
        let packets = match &cfg.exit {
            Exit::WireGuard(_) if !cfg.entry.is_direct() => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "entry hop cannot be combined with a WireGuard exit",
                ));
            }
            Exit::Tor(_) if !cfg.entry.is_direct() => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "entry hop cannot be combined with a Tor exit",
                ));
            }
            Exit::WireGuard(wg) => Some(PacketPath::new(
                wg,
                filter,
                gateway_mac(cfg.gateway).0,
                (Arc::clone(&blocked), cfg.local.clone()),
            )),
            _ => None,
        };
        let buffer =
            || udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; DNS_QUEUE], vec![0u8; DNS_BUFFER]);
        let mut dns_socket = udp::Socket::new(buffer(), buffer());
        // A query to any address is answered as from that address.
        dns_socket
            .bind(DNS_PORT)
            .map_err(|_| io::Error::other("cannot bind the resolver"))?;
        let dns = sockets.add(dns_socket);

        let pin = PinGuard::new(cfg.exit_pin.clone());
        let mut exit_works = ExitHealth::default();
        exit_works.set_pin_gate(pin.gate().clone());
        Ok(Self {
            iface,
            dev,
            sockets,
            dns,
            blocked,
            local: cfg.local.clone(),
            packets,
            filter,
            fake: FakeIps::default(),
            exit_label: if cfg.entry.is_direct() {
                cfg.exit.label()
            } else {
                format!("{} -> {}", cfg.entry.label(), cfg.exit.label())
            },
            exit_works,
            pin,
            exit: Arc::new(cfg.exit.clone()),
            entry: Arc::new(EntryRuntime::new(&cfg.entry)),
            guard: Guard::for_machine(&cfg.exit, &cfg.entry, cfg.echo.is_some()),
            log: ConnLog::with_limit(&cfg.log, cfg.log_rotate_bytes, cfg.log_keep_days)?,
            flows: Flows::default(),
            opened_tx,
            wake,
            journal: cfg.journal.clone(),
        })
    }

    /// Starts what needs the runtime: the tunnel's socket and name lookups.
    pub fn attach(&mut self) {
        if let Some(p) = &mut self.packets {
            p.attach();
        }
    }

    /// The tunnel's socket, to wait on.
    pub fn tunnel_socket(&self) -> Option<Arc<UdpSocket>> {
        self.packets.as_ref().and_then(PacketPath::socket)
    }

    pub fn log_flusher(&self) -> Option<LogFlush> {
        self.log.flusher()
    }

    pub fn count_with(&mut self, sink: crate::CountedSink) {
        self.log.count_with(sink);
    }

    /// How the exit stands: a non-open pin gate overrides any exit; otherwise a
    /// tunnel's own state or a proxy's as its last connection found it.
    pub fn exit_status(&self) -> Option<ExitReport> {
        if let Some(report) = ExitReport::from_pin_gate(self.pin.gate()) {
            return Some(report);
        }
        if let Some(p) = &self.packets {
            return Some(p.status());
        }
        self.exit_works.report()
    }

    pub const fn pin_active(&self) -> bool {
        self.pin.is_active()
    }

    /// One frame from the guest.
    pub fn ingest(&mut self, frame: &[u8]) {
        if let Some(p) = &mut self.packets {
            if p.outbound(frame, &self.log, std::time::Instant::now(), self.pin.block_why()) == Verdict::Stack
            {
                // A connection to the gateway is a local route's, if any.
                match self.filter.classify(frame) {
                    Inbound::Syn(flow) if flow.dst == self.filter.gateway => self.syn(flow, frame),
                    _ => self.dev.rx.push_back(frame.to_vec()),
                }
            }
            return;
        }
        match self.filter.classify(frame) {
            Inbound::Drop => {}
            Inbound::Stack => self.dev.rx.push_back(frame.to_vec()),
            Inbound::Syn(flow) => self.syn(flow, frame),
        }
    }

    /// The exit, to probe.
    pub fn exit(&self) -> Arc<Exit> {
        Arc::clone(&self.exit)
    }

    /// The entry hop runtime, shared across connections and probes.
    pub(crate) fn entry(&self) -> Arc<EntryRuntime> {
        Arc::clone(&self.entry)
    }

    /// The exit's own address is not known yet (far ends of ours hold their
    /// connections until a lookup finds it).
    pub fn awaits_exit_address(&self) -> bool {
        self.guard.awaits()
    }

    /// The rule's shared state, for a lookup running on a task of its own.
    pub(crate) fn guard(&self) -> Guard {
        self.guard.clone()
    }

    pub fn is_packet_exit(&self) -> bool {
        self.packets.is_some()
    }

    /// Starts asking `echo` where the exit is through a packet exit over HTTPS
    /// with multi-provider cross-check (the answer comes from [`Stack::located`]);
    /// false for a stream exit, which is asked on a task of its own.
    pub fn locate_in_tunnel(&mut self, echo: Echo, tls: Arc<rustls::ClientConfig>) -> bool {
        let Some(p) = &mut self.packets else {
            return false;
        };
        p.locate(echo, random_seed(), tls);
        true
    }

    /// Abandons any in-flight packet-exit lookup so a fresh one can replace it.
    pub(crate) fn cancel_tunnel_locate(&mut self) {
        if let Some(p) = &mut self.packets {
            p.cancel_locate();
        }
    }

    /// What a lookup through the tunnel found, once it is done.
    pub fn located(&mut self) -> Option<Result<Verified, NotFound>> {
        self.packets.as_mut()?.located(std::time::Instant::now())
    }

    /// What a probe found of the exit.
    pub fn probed(&mut self, when: Probe, reached: Result<(), ExitError>) {
        self.exit_works.probed(when, reached);
    }

    /// Runs the stack: frames in, DNS answered, bytes moved, frames out.
    pub fn process(&mut self) {
        let now = std::time::Instant::now();
        let paused = self.pin.is_paused();
        if let Some(p) = &mut self.packets {
            p.inbound(&mut self.dev.tx, now, paused);
            p.tick(&self.log, now);
        }
        self.iface.poll(Instant::now(), &mut self.dev, &mut self.sockets);
        let flows = &self.flows;
        let allow_onion = matches!(*self.exit, Exit::Tor(_));
        resolver::answer_all(
            self.sockets.get_mut::<udp::Socket>(self.dns),
            self.packets.is_none().then_some(&mut self.fake),
            &self.blocked,
            (&self.local, self.filter.gateway),
            allow_onion,
            |ip| flows.uses(ip),
            &self.log,
        );
        let mut done = Vec::new();
        for (flow, l) in &mut self.flows.live {
            let fate = l.conn.pump(self.sockets.get_mut::<tcp::Socket>(l.handle), now);
            if fate != Fate::Alive {
                done.push((*flow, fate));
            }
        }
        // Out first: a socket that was just aborted still has its reset to send.
        self.flush();
        for (flow, fate) in done {
            let Some(l) = self.flows.live.remove(&flow) else {
                continue;
            };
            self.sockets.remove(l.handle);
            if let Some((name, why)) = &l.conn.refused {
                self.log.record(&Entry::Refuse {
                    proto: "tcp",
                    dest: &format!("{name}:{}", flow.dst_port),
                    why,
                });
            }
            self.log.record(&Entry::Close {
                id: l.conn.id,
                sent: l.conn.sent,
                received: l.conn.received,
                reset: fate == Fate::Reset,
            });
            l.conn.end(fate);
        }
    }

    /// Sends all that is ready: smoltcp emits one segment per socket per pass.
    fn flush(&mut self) {
        let now = Instant::now();
        for _ in 0..MAX_EGRESS_PASSES {
            if self.iface.poll_egress(now, &mut self.dev, &mut self.sockets) == PollResult::None {
                break;
            }
        }
    }

    /// How long until the stack has something to do on its own.
    pub fn delay(&mut self) -> Duration {
        let idle = if self.packets.is_some() {
            TUNNEL_TICK
        } else if self.flows.is_empty() {
            IDLE_EMPTY
        } else {
            IDLE_BUSY
        };
        self.iface
            .poll_delay(Instant::now(), &self.sockets)
            .map_or(idle, |d| Duration::from(d).min(idle))
    }

    /// Frames for the guest, appended to `out` as the stream carries them.
    pub fn take_frames(&mut self, out: &mut Vec<u8>) {
        for frame in self.dev.tx.drain(..) {
            encode(&frame, out);
        }
    }
}
