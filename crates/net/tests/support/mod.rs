//! A guest for the network tests: a second smoltcp stack on the other end of the NIC
//! stream, and SOCKS5 servers on the host loopback that play the exit.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    dead_code,
    reason = "test helpers fail the test on purpose; each test file uses a part"
)]

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::time::{Duration, Instant as StdInstant};

use anclav_net::{Blocked, Config, Exit, Proxy};
use smoltcp::iface::{Config as IfaceConfig, Interface, SocketHandle, SocketSet};
use smoltcp::phy::{self, DeviceCapabilities, Medium};
use smoltcp::socket::{tcp, udp};
use smoltcp::time::Instant;
use smoltcp::wire::{EthernetAddress, HardwareAddress, IpAddress, IpCidr};

pub const GUEST_MAC: [u8; 6] = [0x52, 0x54, 0, 0x12, 0x34, 0x56];
pub const GUEST: Ipv4Addr = Ipv4Addr::new(10, 0, 2, 15);
pub const GATEWAY: Ipv4Addr = Ipv4Addr::new(10, 0, 2, 2);

#[derive(Default)]
struct Dev {
    rx: VecDeque<Vec<u8>>,
    tx: Vec<Vec<u8>>,
}
struct Rx(Vec<u8>);
struct Tx<'a>(&'a mut Vec<Vec<u8>>);
impl phy::RxToken for Rx {
    fn consume<R, F: FnOnce(&[u8]) -> R>(self, f: F) -> R {
        f(&self.0)
    }
}
impl phy::TxToken for Tx<'_> {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(self, len: usize, f: F) -> R {
        let mut b = vec![0u8; len];
        let r = f(&mut b);
        self.0.push(b);
        r
    }
}
impl phy::Device for Dev {
    type RxToken<'a> = Rx;
    type TxToken<'a> = Tx<'a>;
    fn receive(&mut self, _: Instant) -> Option<(Rx, Tx<'_>)> {
        let f = self.rx.pop_front()?;
        Some((Rx(f), Tx(&mut self.tx)))
    }
    fn transmit(&mut self, _: Instant) -> Option<Tx<'_>> {
        Some(Tx(&mut self.tx))
    }
    fn capabilities(&self) -> DeviceCapabilities {
        let mut c = DeviceCapabilities::default();
        c.medium = Medium::Ethernet;
        c.max_transmission_unit = 1514;
        c
    }
}

pub struct Guest {
    iface: Interface,
    dev: Dev,
    pub sockets: SocketSet<'static>,
    nic: UnixStream,
    inbuf: Vec<u8>,
    log: tempfile::TempDir,
}

impl Guest {
    /// Starts the host side on a thread with `exit`, and a guest stack facing it.
    pub fn start(exit: Exit) -> Self {
        Self::start_blocking(exit, Vec::new())
    }

    /// As `start`, with names on the block list.
    pub fn start_blocking(exit: Exit, blocked: Vec<Blocked>) -> Self {
        Self::start_with(exit, blocked, anclav_net::LocalRoutes::default())
    }

    /// As `start`, with names on the block list and local routes.
    pub fn start_with(exit: Exit, blocked: Vec<Blocked>, local: anclav_net::LocalRoutes) -> Self {
        let (guest_end, host_end) = UnixStream::pair().unwrap();
        let log = tempfile::tempdir().unwrap();
        let cfg = Config {
            exit,
            entry: anclav_net::Entry::Direct,
            guest_mac: GUEST_MAC,
            guest: GUEST,
            prefix_len: 24,
            gateway: GATEWAY,
            dns: Ipv4Addr::new(10, 0, 2, 3),
            log: log.path().join("net.log"),
            log_keep_days: 7,
            log_rotate_bytes: anclav_net::ROTATE_AT,
            blocked,
            local,
            echo: None,
            exit_pin: anclav_net::ExitPin::Off,
            pin_check_interval: None,
            journal: None,
        };
        let net = anclav_net::Network::new(host_end, &cfg).unwrap();
        std::thread::spawn(move || net.run());
        Self::from_nic(guest_end, log)
    }

    pub fn from_nic(guest_end: UnixStream, log: tempfile::TempDir) -> Self {
        guest_end.set_nonblocking(true).unwrap();
        let mut dev = Dev::default();
        let ic = IfaceConfig::new(HardwareAddress::Ethernet(EthernetAddress(GUEST_MAC)));
        let mut iface = Interface::new(ic, &mut dev, Instant::now());
        iface.update_ip_addrs(|a| a.push(IpCidr::new(IpAddress::Ipv4(GUEST), 24)).unwrap());
        iface.routes_mut().add_default_ipv4_route(GATEWAY).unwrap();
        Self {
            iface,
            dev,
            sockets: SocketSet::new(Vec::new()),
            nic: guest_end,
            inbuf: Vec::new(),
            log,
        }
    }

    pub fn step(&mut self) {
        let mut buf = vec![0u8; 65536];
        while let Ok(n) = self.nic.read(&mut buf) {
            if n == 0 {
                break;
            }
            self.inbuf.extend_from_slice(&buf[..n]);
        }
        while self.inbuf.len() >= 4 {
            let len = u32::from_be_bytes(self.inbuf[..4].try_into().unwrap()) as usize;
            if self.inbuf.len() < 4 + len {
                break;
            }
            self.dev.rx.push_back(self.inbuf[4..4 + len].to_vec());
            self.inbuf.drain(..4 + len);
        }
        self.iface.poll(Instant::now(), &mut self.dev, &mut self.sockets);
        for f in self.dev.tx.drain(..) {
            let mut out = u32::try_from(f.len()).unwrap().to_be_bytes().to_vec();
            out.extend_from_slice(&f);
            self.nic.set_nonblocking(false).unwrap();
            self.nic.write_all(&out).unwrap();
            self.nic.set_nonblocking(true).unwrap();
        }
    }

    /// Steps until `done` holds, at most five seconds.
    pub fn until(&mut self, what: &str, done: impl FnMut(&mut Self) -> bool) {
        self.until_within(Duration::from_secs(5), what, done);
    }

    pub fn until_within(&mut self, limit: Duration, what: &str, mut done: impl FnMut(&mut Self) -> bool) {
        let t = StdInstant::now();
        while !done(self) {
            assert!(t.elapsed() < limit, "timed out waiting for {what}");
            self.step();
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    pub fn tcp(&mut self, dst: Ipv4Addr, port: u16, local_port: u16) -> SocketHandle {
        self.tcp_with(dst, port, local_port, 65536)
    }

    /// A socket with little memory, for tests that open hundreds.
    pub fn tcp_small(&mut self, dst: Ipv4Addr, port: u16, local_port: u16) -> SocketHandle {
        self.tcp_with(dst, port, local_port, 1024)
    }

    fn tcp_with(&mut self, dst: Ipv4Addr, port: u16, local_port: u16, buffer: usize) -> SocketHandle {
        let mut s = tcp::Socket::new(
            tcp::SocketBuffer::new(vec![0; buffer]),
            tcp::SocketBuffer::new(vec![0; buffer]),
        );
        s.connect(self.iface.context(), (IpAddress::Ipv4(dst), port), local_port)
            .unwrap();
        self.sockets.add(s)
    }

    pub fn sock(&mut self, h: SocketHandle) -> &mut tcp::Socket<'static> {
        self.sockets.get_mut::<tcp::Socket>(h)
    }

    /// Sends `data` from the guest's UDP port and waits for one answer, and from
    /// where it came.
    pub fn ask_udp(&mut self, port: u16, to: (Ipv4Addr, u16), data: &[u8]) -> (Vec<u8>, Ipv4Addr) {
        let buf = || udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 8], vec![0; 8192]);
        let mut u = udp::Socket::new(buf(), buf());
        u.bind(port).unwrap();
        let h = self.sockets.add(u);
        self.sockets
            .get_mut::<udp::Socket>(h)
            .send_slice(data, (IpAddress::Ipv4(to.0), to.1))
            .unwrap();
        let mut got = None;
        self.until("the answer", |g| {
            if let Ok((d, meta)) = g.sockets.get_mut::<udp::Socket>(h).recv() {
                let IpAddress::Ipv4(from) = meta.endpoint.addr;
                got = Some((d.to_vec(), from));
            }
            got.is_some()
        });
        got.unwrap()
    }

    /// Steps until the test exit reports something.
    pub fn event(&mut self, events: &mpsc::Receiver<String>) -> String {
        let mut got = None;
        self.until("the exit's report", |_| {
            got = events.try_recv().ok();
            got.is_some()
        });
        got.unwrap()
    }

    /// The log once it holds every one of `texts`: its writer runs on a thread of
    /// its own, so a line shows up a moment after the event it records.
    pub fn logged(&mut self, texts: &[&str]) -> String {
        self.until("the log lines", |g| {
            let log = g.log();
            texts.iter().all(|t| log.contains(t))
        });
        self.log()
    }

    /// Both files of the connection log: connections, then refusals.
    pub fn log(&self) -> String {
        let read = |name: &str| std::fs::read_to_string(self.log.path().join(name)).unwrap_or_default();
        read("net.log") + &read(anclav_net::REFUSALS_FILE)
    }
}

/// What a test exit does once the SOCKS5 handshake is done.
pub type Behaviour = fn(TcpStream, &mpsc::Sender<String>);

/// A SOCKS5 server without login on the host loopback. It reports each request as
/// "host:port", answers after `delay`, then hands the connection to `then`.
pub fn socks5_with(delay: Duration, then: Behaviour) -> (u16, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for conn in listener.incoming() {
            let mut c = conn.unwrap();
            let tx = tx.clone();
            std::thread::spawn(move || {
                let mut b = [0u8; 512];
                if c.read_exact(&mut b[..3]).is_err() {
                    return;
                }
                c.write_all(&[5, 0]).unwrap();
                c.read_exact(&mut b[..4]).unwrap();
                let dest = if b[3] == 3 {
                    c.read_exact(&mut b[..1]).unwrap();
                    let n = usize::from(b[0]);
                    c.read_exact(&mut b[..n]).unwrap();
                    String::from_utf8_lossy(&b[..n]).into_owned()
                } else {
                    c.read_exact(&mut b[..4]).unwrap();
                    Ipv4Addr::new(b[0], b[1], b[2], b[3]).to_string()
                };
                c.read_exact(&mut b[..2]).unwrap();
                let port = u16::from_be_bytes([b[0], b[1]]);
                tx.send(format!("{dest}:{port}")).unwrap();
                std::thread::sleep(delay);
                if c.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).is_ok() {
                    then(c, &tx);
                }
            });
        }
    });
    (port, rx)
}

/// Echoes, then says how the guest's side ended: "eof" or "reset".
pub fn echo(mut c: TcpStream, events: &mpsc::Sender<String>) {
    let mut b = [0u8; 4096];
    loop {
        match c.read(&mut b) {
            Ok(0) => return drop(events.send("eof".into())),
            Ok(n) => {
                if c.write_all(&b[..n]).is_err() {
                    return drop(events.send("reset".into()));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => {
                return drop(events.send("reset".into()));
            }
            Err(e) => return drop(events.send(format!("error {e}"))),
        }
    }
}

pub fn echo_socks5() -> (u16, mpsc::Receiver<String>) {
    socks5_with(Duration::ZERO, echo)
}

/// The test's SOCKS5 server standing in for a remote proxy (a proxy really on this
/// computer gets names only as addresses checked first, ADR 0035).
pub fn socks_exit(port: u16) -> Exit {
    Exit::Socks5(Proxy::new("127.0.0.1", port, None).unwrap().as_if_remote())
}

/// Everything the guest's socket has received so far, appended to `into`.
pub fn drain(s: &mut tcp::Socket<'_>, into: &mut Vec<u8>) {
    while s.can_recv() {
        s.recv(|b| {
            into.extend_from_slice(b);
            (b.len(), ())
        })
        .unwrap();
    }
}
