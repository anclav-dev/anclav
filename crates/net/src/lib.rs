//! The guest's network, on the host side of its NIC.
//!
//! The VMM hands [`Network`] its end of the NIC's stream socket. Behind it a userspace
//! stack plays an ordinary network: a gateway, a resolver, the internet beyond. In
//! truth every TCP connection of the guest ends here and is opened again through the
//! profile's [`Exit`]; DNS is answered here with addresses that stand for names
//! ([`dns`]); other UDP, IPv6 and anything aimed at the host or its networks
//! ([`policy`]) goes nowhere. Each connection is written to a log.
//! Design: docs/adr/0004-network-exit.md.

mod admit;
mod block;
mod conn;
mod controls;
mod device;
mod dns;
mod entry;
mod exit;
mod fakeip;
#[cfg(test)]
mod fixtures_out;
mod flows;
mod frame;
#[cfg(feature = "fuzzing")]
pub mod fuzzing;
mod guard;
mod guard_screen;
mod health;
mod intercept;
mod local;
pub mod locate;
mod locate_v4;
mod log;
mod pin;
mod policy;
mod reach;
pub mod reputation;
mod resolver;
mod sniff;
pub mod ssh_tunnel;
mod stack;
#[cfg(feature = "test-peer")]
pub mod test_peer;
mod tor;
mod wg;
mod why;

use std::io::{self, ErrorKind};
use std::net::Ipv4Addr;
use std::os::unix::net::UnixStream as StdUnixStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::time::Duration;

use tokio::net::{UdpSocket, UnixStream};
use tokio::sync::{Notify, mpsc};

pub use block::Blocked;
pub use controls::{ExitCheck, Locate, PinControl, TorControl};
pub use entry::{Entry, EntryProxy, WgClient};
pub use exit::{
    Auth, Exit, ExitError, Host, Names, Proxy, ProxyAnswer, ProxyProtocolProbe, SshSocks, Target, Upstream,
    probe_proxy_protocol,
};
pub use health::ExitReport;
pub use intercept::{
    Authority, AuthorityError, BODY_READ, Exchange, Head, Journal, Kind, Passed, Record, RecordSink, Watched,
    decode,
};
pub use local::{LocalRoute, LocalRoutes};
pub use locate::{
    ECHO, ECHO_COUNTRY_IS, ECHO_IPINFO, Echo, EchoFormat, Located, Location, NotFound, PROVIDERS, Verified,
};
pub use log::{Counted, CountedSink, LogFlush, REFUSALS_FILE, ROTATE_AT};
pub use pin::{DEFAULT_PIN_CHECK_INTERVAL, ExitPin, PinGate, PinMismatch, PinMode};
pub use reach::{REACH_TIMEOUT, Reached, reach, reach_via};
pub use ssh_tunnel::{
    ProbedHostKey, ProxyPipe, SSH_EXIT_PID_FILE, SshTunnel, SshTunnelConfig, SshTunnelError,
    host_key_from_keyscan, probe_ssh_host_key, probe_ssh_host_key_via, reap_orphan_ssh_tunnel,
};
pub use tor::{TOR_BOOTSTRAP_TIMEOUT, TOR_CONNECT_TIMEOUT, TorConfig, TorError, TorExit};
pub use wg::{WgConfig, WgConfigError, WgKeys};
pub use why::{Hop, Why};

use crate::controls::{Done, Lookup, TaggedLookup, TorDone, probe};
use crate::device::{READ_BUDGET, READ_CHUNK, flush_nic, read_some};
use crate::health::Probe;
use crate::stack::Stack;

/// How soon a lookup of the exit's own address is tried again while it is unknown.
const ADDRESS_RETRY: Duration = Duration::from_secs(10);

/// Retries exit-address lookup while unknown (ADR 0035).
fn address_retry() -> tokio::time::Interval {
    tokio::time::interval_at(tokio::time::Instant::now() + ADDRESS_RETRY, ADDRESS_RETRY)
}

#[derive(Debug, Clone)]
pub struct Config {
    pub exit: Exit,
    /// Optional fail-closed first hop before `exit` (ADR 0029); `Direct` by default.
    pub entry: Entry,
    pub guest_mac: [u8; 6],
    pub guest: Ipv4Addr,
    pub prefix_len: u8,
    pub gateway: Ipv4Addr,
    pub dns: Ipv4Addr,
    /// The connection log, appended to.
    pub log: PathBuf,
    /// Days the connection log keeps its lines.
    pub log_keep_days: u32,
    /// Per-file connection log rotation limit in bytes (`0` uses [`ROTATE_AT`]).
    pub log_rotate_bytes: u64,
    /// Names refused before any exit (presets and profile list): non-existent for the guest.
    pub blocked: Vec<Blocked>,
    /// Servers on the host's side the profile opened on purpose (ADR 0016).
    pub local: LocalRoutes,
    /// Service asked where the exit is ([`ECHO`]), on start and [`Locate::run`]; none: never.
    pub echo: Option<Echo>,
    /// Optional fail-closed lock on the observed exit IP or country.
    pub exit_pin: ExitPin,
    /// Re-verification cadence while `exit_pin` is active; none uses [`DEFAULT_PIN_CHECK_INTERVAL`].
    pub pin_check_interval: Option<Duration>,
    /// The agents' request journal (ADR 0025); none: no connection is read.
    pub journal: Option<Arc<Journal>>,
}

/// Told how the exit stands whenever that changes (a tunnel up or down, or pin paused).
pub type StatusSink = Box<dyn Fn(&ExitReport) + Send>;

/// Told where the exit is each time a lookup ends.
pub type LocatedSink = Box<dyn Fn(&Location) + Send>;

type PinChannel = (
    mpsc::UnboundedSender<(ExitPin, Done)>,
    mpsc::UnboundedReceiver<(ExitPin, Done)>,
);

/// The guest's network, set up and ready to serve.
pub struct Network {
    nic: StdUnixStream,
    stack: Stack,
    opened: mpsc::UnboundedReceiver<(frame::Flow, conn::Opened)>,
    wake: Arc<Notify>,
    status: Option<StatusSink>,
    asked: (mpsc::UnboundedSender<Done>, mpsc::UnboundedReceiver<Done>),
    echo: Option<Echo>,
    located: Option<LocatedSink>,
    locate: (mpsc::UnboundedSender<Done>, mpsc::UnboundedReceiver<Done>),
    pin: PinChannel,
    pin_interval: Duration,
    tor: (mpsc::UnboundedSender<TorDone>, mpsc::UnboundedReceiver<TorDone>),
    live_bytes: Arc<AtomicU64>,
    #[cfg(feature = "test-peer")]
    test_tls: Option<Arc<rustls::ClientConfig>>,
}

impl std::fmt::Debug for Network {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Network")
            .field("stack", &self.stack)
            .finish_non_exhaustive()
    }
}

/// Waits until the tunnel's socket has something, or forever without one.
async fn tunnel_readable(socket: Option<Arc<UdpSocket>>) -> io::Result<()> {
    match socket {
        Some(s) => s.readable().await,
        None => std::future::pending().await,
    }
}

impl Network {
    /// Everything that can fail on bad settings (the log, the stack) fails here, so a
    /// machine never starts without its network.
    pub fn new(nic: StdUnixStream, cfg: &Config) -> io::Result<Self> {
        let wake = Arc::new(Notify::new());
        let (opened_tx, opened) = mpsc::unbounded_channel();
        let stack = Stack::new(cfg, opened_tx, Arc::clone(&wake))?;
        Ok(Self {
            nic,
            stack,
            opened,
            wake,
            status: None,
            asked: mpsc::unbounded_channel(),
            echo: cfg.echo,
            located: None,
            locate: mpsc::unbounded_channel(),
            pin: mpsc::unbounded_channel(),
            pin_interval: cfg.pin_check_interval.unwrap_or(DEFAULT_PIN_CHECK_INTERVAL),
            tor: mpsc::unbounded_channel(),
            live_bytes: Arc::new(AtomicU64::new(0)),
            #[cfg(feature = "test-peer")]
            test_tls: None,
        })
    }

    /// Test-only: trusts a mock CA DER certificate for exit-location TLS lookups.
    #[cfg(feature = "test-peer")]
    pub fn with_test_locate_ca(&mut self, ca_der: Vec<u8>) {
        let mut roots = rustls::RootCertStore::empty();
        if roots.add(rustls::pki_types::CertificateDer::from(ca_der)).is_ok() {
            self.test_tls = locate::config(roots).ok().or_else(|| self.test_tls.take());
        }
    }

    /// Test-only: trusts the certificates of `pem` too for the network's own pages.
    #[cfg(feature = "test-peer")]
    pub fn with_test_locate_ca_pem(&mut self, pem: &str) {
        self.test_tls = test_peer::provider::trust_for_tests(pem).or_else(|| self.test_tls.take());
    }

    /// A way to have the exit's address asked again while the network serves.
    pub fn locate(&self) -> Locate {
        Locate(self.locate.0.clone())
    }
    /// Where each lookup's answer goes.
    pub fn on_located(&mut self, sink: impl Fn(&Location) + Send + 'static) {
        self.located = Some(Box::new(sink));
    }

    /// A way to have the exit checked again while the network serves.
    pub fn exit_check(&self) -> ExitCheck {
        ExitCheck(self.asked.0.clone())
    }
    /// A way to update the active exit pin while the network serves.
    pub fn pin_control(&self) -> PinControl {
        PinControl(self.pin.0.clone())
    }
    /// A way to rotate the embedded Tor circuit while the network serves.
    pub fn tor_control(&self) -> TorControl {
        TorControl(self.tor.0.clone())
    }
    /// Lock-free counter of live bytes transferred across the guest NIC (read + write).
    pub fn live_bytes(&self) -> Arc<AtomicU64> {
        Arc::clone(&self.live_bytes)
    }
    /// Writes out the connection log on request, e.g. before the process exits.
    pub fn log_flusher(&self) -> Option<LogFlush> {
        self.stack.log_flusher()
    }

    /// Where what the log counts goes (bytes of closed connections, refusals).
    pub fn on_counted(&mut self, sink: impl Fn(Counted<'_>) + Send + Sync + 'static) {
        self.stack.count_with(Box::new(sink));
    }

    /// Where the exit's state goes when it changes.
    pub fn on_status(&mut self, sink: impl Fn(&ExitReport) + Send + 'static) {
        self.status = Some(Box::new(sink));
    }
    /// Associates an explicit SSH tunnel reconnect counter with this network.
    pub fn with_ssh_reconnects(&mut self, counter: Arc<AtomicU64>) {
        self.stack.set_ssh_reconnects(counter);
    }

    /// Serves until the VM goes away. Blocks; run it on a thread of its own.
    pub fn run(self) -> io::Result<()> {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(self.serve())
    }

    async fn serve(self) -> io::Result<()> {
        let Self {
            nic,
            mut stack,
            mut opened,
            wake,
            status,
            asked: (_, mut asked),
            echo,
            located,
            locate: (_, mut locate_asked),
            pin: (_, mut pin_asked),
            pin_interval,
            tor: (_, mut tor_asked),
            live_bytes,
            #[cfg(feature = "test-peer")]
            test_tls,
        } = self;
        nic.set_nonblocking(true)?;
        let nic = UnixStream::from_std(nic)?;
        stack.attach();
        let (found_tx, mut found) = mpsc::unbounded_channel();
        probe(stack.exit(), stack.entry(), Probe::Start, None, &found_tx);
        let (located_tx, mut located_rx) = mpsc::unbounded_channel::<TaggedLookup>();
        let mut lookup = Lookup::default();
        let run_lookup = |lookup: &mut Lookup, stack: &mut Stack, done: Option<Done>, supersede: bool| {
            lookup.trigger(
                stack,
                echo,
                done,
                supersede,
                &located_tx,
                #[cfg(feature = "test-peer")]
                test_tls.clone(),
            );
        };
        run_lookup(&mut lookup, &mut stack, None, false);
        let (mut answering, mut tor_reply, mut told) = (Vec::<Done>::new(), None::<(TorDone, bool)>, None);
        let mut inbuf = Vec::with_capacity(READ_BUDGET + READ_CHUNK);
        let (mut out, mut out_at) = (Vec::new(), 0);
        let mut pin_timer =
            tokio::time::interval_at(tokio::time::Instant::now() + pin_interval, pin_interval);
        pin_timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut address_timer = address_retry();
        loop {
            let delay = stack.delay();
            let pin_polling = stack.pin_active() && echo.is_some();
            tokio::select! {
                r = nic.readable() => r?,
                r = nic.writable(), if out_at < out.len() => r?,
                Some((flow, outcome)) = opened.recv() => stack.opened(flow, outcome),
                Some(done) = asked.recv() => {
                    probe(stack.exit(), stack.entry(), Probe::Asked, Some(done), &found_tx);
                    if pin_polling { run_lookup(&mut lookup, &mut stack, None, false); }
                }
                Some((when, reached, done)) = found.recv() => {
                    stack.probed(when, reached);
                    answering.extend(done);
                }
                Some(done) = locate_asked.recv() => run_lookup(&mut lookup, &mut stack, Some(done), false),
                Some((gen_id, outcome)) = located_rx.recv() => lookup.end(&mut stack, gen_id, outcome, located.as_ref()),
                Some((new_pin, done)) = pin_asked.recv() => {
                    stack.set_pin(new_pin);
                    answering.push(done);
                    if stack.pin_active() && echo.is_some() { run_lookup(&mut lookup, &mut stack, None, true); }
                }
                Some(done) = tor_asked.recv() => {
                    let rotated = stack.new_tor_circuit();
                    tor_reply = Some((done, rotated));
                    if rotated && echo.is_some() { run_lookup(&mut lookup, &mut stack, None, true); }
                }
                _ = pin_timer.tick(), if pin_polling => run_lookup(&mut lookup, &mut stack, None, false),
                _ = address_timer.tick(), if stack.awaits_exit_address() => run_lookup(&mut lookup, &mut stack, None, false),
                () = wake.notified() => {}
                () = tokio::time::sleep(delay) => {}
                r = tunnel_readable(stack.tunnel_socket()) => r?,
            }
            while let Ok((flow, outcome)) = opened.try_recv() {
                stack.opened(flow, outcome);
            }
            if stack.check_ssh_reconnect() && echo.is_some() {
                run_lookup(&mut lookup, &mut stack, None, true);
            }
            if !read_some(&nic, &mut inbuf, &live_bytes)? {
                return Ok(());
            }
            step_stack(&mut stack, &mut inbuf, &mut lookup, located.as_ref(), status.as_ref(), &mut told, &mut answering, &mut out)?;
            flush_nic(&nic, &mut out, &mut out_at, &live_bytes)?;
            if let Some((done, rotated)) = tor_reply.take() {
                let _ = done.send(rotated);
            }
        }
    }
}

#[expect(clippy::too_many_arguments, reason = "network loop step helper")]
fn step_stack(
    stack: &mut Stack,
    inbuf: &mut Vec<u8>,
    lookup: &mut Lookup,
    located: Option<&LocatedSink>,
    status: Option<&StatusSink>,
    told: &mut Option<ExitReport>,
    answering: &mut Vec<Done>,
    out: &mut Vec<u8>,
) -> io::Result<()> {
    device::decode(inbuf, |frame| stack.ingest(frame))
        .map_err(|()| io::Error::new(ErrorKind::InvalidData, "NIC stream out of step"))?;
    stack.process();
    if let Some(outcome) = stack.located() {
        lookup.end_tunnel(stack, outcome, located);
    }
    let now = stack.exit_status();
    if now != *told {
        if let (Some(sink), Some(report)) = (status, &now) {
            sink(report);
        }
        *told = now;
    }
    for done in answering.drain(..) {
        let _ = done.send(());
    }
    stack.take_frames(out);
    Ok(())
}

#[cfg(test)]
#[path = "flush_tests.rs"]
mod flush_tests;
