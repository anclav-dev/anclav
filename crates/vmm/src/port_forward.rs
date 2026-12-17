//! Host-side one-way port bridge manager (ADR 0023).
//!
//! Binds strictly to `127.0.0.1` (never `0.0.0.0`) and opens one stream over
//! `ports.sock` (`vsock:7004`) per accepted host TCP connection. Pinned ports
//! auto-forward whenever the guest reports them listening, and an open forward
//! stays bound to the same `127.0.0.1` port across guest dev-server restarts
//! until closed explicitly (`PortClose`) or when the VM stops.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::net::{Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, SocketAddrV4, TcpListener};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use anclav_domain::{
    GUEST_PORTS_MAX, GuestPort, PINNED_PORTS_MAX, PortStatus, is_reserved_port, sanitize_process_name,
    validate_port,
};
use socket2::{Domain, Protocol, Socket, Type};

use crate::port_forward_io::{LiveConns, accept_loop};
use crate::status::StatusBoard;

/// Upper bound on concurrently bound host forwards per VM (caps FDs and threads).
const MAX_ACTIVE_FORWARDS: usize = GUEST_PORTS_MAX;

#[derive(Debug)]
struct ActiveForward {
    host_port: u16,
    last_process: String,
    stop: Arc<AtomicBool>,
    wake_tx: UnixStream,
    live_conns: Arc<LiveConns>,
    handle: Option<JoinHandle<()>>,
    /// The wildcard addresses of the same port, held unused ([`reserve_wildcards`]).
    _reserved: Vec<Socket>,
}

impl Drop for ActiveForward {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = self.wake_tx.write_all(&[1]);
        let _ = self.wake_tx.shutdown(Shutdown::Both);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        // Terminate any active keep-alive / WebSocket splices after accept stops.
        self.live_conns.shutdown_all();
    }
}

#[derive(Debug, Default)]
struct PortState {
    detected: Vec<GuestPort>,
    pinned: BTreeSet<u16>,
    forwards: BTreeMap<u16, ActiveForward>,
}

impl PortState {
    fn snapshot(&self) -> Vec<PortStatus> {
        let mut by_port: BTreeMap<u16, PortStatus> = BTreeMap::new();
        for p in &self.detected {
            by_port.insert(
                p.port,
                PortStatus {
                    guest_port: p.port,
                    process: p.process.clone(),
                    host_port: self.forwards.get(&p.port).map(|f| f.host_port),
                    pinned: self.pinned.contains(&p.port),
                    listening: true,
                },
            );
        }
        for (&port, fwd) in &self.forwards {
            by_port.entry(port).or_insert_with(|| PortStatus {
                guest_port: port,
                process: fwd.last_process.clone(),
                host_port: Some(fwd.host_port),
                pinned: self.pinned.contains(&port),
                listening: false,
            });
        }
        by_port.into_values().collect()
    }
}

/// Manages host loopback listeners for one running VM.
/// Lock order is strictly acyclic: `PortManager::state` → `StatusBoard::state`.
#[derive(Debug)]
pub struct PortManager {
    ports_socket: PathBuf,
    board: Arc<StatusBoard>,
    state: Mutex<PortState>,
    active_conns: Arc<AtomicUsize>,
    live_bytes: Arc<AtomicU64>,
}

impl PortManager {
    pub fn new(ports_socket: PathBuf, board: Arc<StatusBoard>, pinned_ports: &[u16]) -> Arc<Self> {
        let pinned = sanitize_pinned(pinned_ports.iter().copied());
        Arc::new(Self {
            ports_socket,
            board,
            state: Mutex::new(PortState {
                detected: Vec::new(),
                pinned,
                forwards: BTreeMap::new(),
            }),
            active_conns: Arc::new(AtomicUsize::new(0)),
            live_bytes: Arc::new(AtomicU64::new(0)),
        })
    }

    /// Lock-free counter of bytes relayed through forwarded localhost ports.
    pub fn live_bytes(&self) -> Arc<AtomicU64> {
        Arc::clone(&self.live_bytes)
    }

    /// Replaces the guest's detected listening ports, keeping existing user-opened
    /// or pinned forwards bound across dev-server restarts and auto-opening forwards
    /// for newly detected pinned ports.
    pub fn update_detected(&self, ports: Vec<GuestPort>) {
        let normalized = normalize_detected(ports);
        let mut st = self.lock();
        for p in &normalized {
            if let Some(fwd) = st.forwards.get_mut(&p.port)
                && !p.process.is_empty()
            {
                fwd.last_process.clone_from(&p.process);
            }
        }
        st.detected = normalized;
        self.open_pinned_forwards(&mut st);
        self.board.set_ports(st.snapshot());
    }

    /// Opens (or returns the already-open) host `127.0.0.1` forward for `guest_port`.
    pub fn open(&self, guest_port: u16) -> Result<u16, String> {
        validate_port(guest_port).map_err(|e| e.to_string())?;
        let mut st = self.lock();
        if let Some(existing) = st.forwards.get(&guest_port) {
            return Ok(existing.host_port);
        }
        let Some(found) = st.detected.iter().find(|p| p.port == guest_port) else {
            return Err(format!("port {guest_port} is not listening in the machine"));
        };
        if st.forwards.len() >= MAX_ACTIVE_FORWARDS {
            return Err(format!(
                "at most {MAX_ACTIVE_FORWARDS} forwarded ports can be open at once"
            ));
        }
        let process = found.process.clone();
        let fwd = self.spawn_forward(guest_port, process)?;
        let host_port = fwd.host_port;
        st.forwards.insert(guest_port, fwd);
        self.board.set_ports(st.snapshot());
        Ok(host_port)
    }

    /// Closes an active host forward for `guest_port`, if any, terminating live splices.
    pub fn close(&self, guest_port: u16) {
        let removed = {
            let mut st = self.lock();
            let removed = st.forwards.remove(&guest_port);
            self.board.set_ports(st.snapshot());
            removed
        };
        drop(removed);
    }

    /// Replaces the pinned ports set live, auto-forwarding any currently listening pinned port.
    pub fn set_pinned(&self, ports: Vec<u16>) {
        let mut st = self.lock();
        st.pinned = sanitize_pinned(ports);
        self.open_pinned_forwards(&mut st);
        self.board.set_ports(st.snapshot());
    }

    fn open_pinned_forwards(&self, st: &mut PortState) {
        let to_open: Vec<(u16, String)> = st
            .detected
            .iter()
            .filter(|p| st.pinned.contains(&p.port) && !st.forwards.contains_key(&p.port))
            .map(|p| (p.port, p.process.clone()))
            .collect();
        for (port, process) in to_open {
            if st.forwards.len() >= MAX_ACTIVE_FORWARDS {
                crate::diag::diag!("auto-forward pinned port {port} skipped: forward limit reached");
                break;
            }
            match self.spawn_forward(port, process) {
                Ok(fwd) => {
                    st.forwards.insert(port, fwd);
                }
                Err(e) => {
                    crate::diag::diag!("auto-forward pinned port {port} failed: {e}");
                }
            }
        }
    }

    /// Closes every active host listener, terminates live splices, and clears reported ports.
    pub fn close_all(&self) {
        let closed: Vec<ActiveForward> = {
            let mut st = self.lock();
            st.detected.clear();
            let closed = std::mem::take(&mut st.forwards).into_values().collect();
            self.board.set_ports(Vec::new());
            closed
        };
        drop(closed);
    }

    #[cfg(test)]
    pub(crate) fn active_conns_count(&self) -> usize {
        self.active_conns.load(Ordering::Acquire)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, PortState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn spawn_forward(&self, guest_port: u16, last_process: String) -> Result<ActiveForward, String> {
        let listener = bind_loopback(guest_port)
            .or_else(|_| bind_loopback(0))
            .map_err(|e| format!("bind 127.0.0.1 for port {guest_port}: {e}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("configure port {guest_port} listener: {e}"))?;
        let host_port = listener
            .local_addr()
            .map_err(|e| format!("read bound port: {e}"))?
            .port();
        let reserved = reserve_wildcards(host_port);
        let (wake_rx, wake_tx) =
            UnixStream::pair().map_err(|e| format!("create wake channel for port {guest_port}: {e}"))?;
        wake_rx
            .set_nonblocking(true)
            .map_err(|e| format!("configure wake channel for port {guest_port}: {e}"))?;
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let live_conns = Arc::new(LiveConns::new(Arc::clone(&self.live_bytes)));
        let thread_live = Arc::clone(&live_conns);
        let socket = self.ports_socket.clone();
        let active = Arc::clone(&self.active_conns);
        let handle = std::thread::Builder::new()
            .name(format!("port-fwd-{guest_port}"))
            .spawn(move || {
                accept_loop(
                    &listener,
                    &wake_rx,
                    &thread_stop,
                    &socket,
                    guest_port,
                    &active,
                    &thread_live,
                );
            })
            .map_err(|e| format!("spawn port forwarder: {e}"))?;
        Ok(ActiveForward {
            host_port,
            last_process,
            stop,
            wake_tx,
            live_conns,
            handle: Some(handle),
            _reserved: reserved,
        })
    }
}

impl Drop for PortManager {
    fn drop(&mut self) {
        self.close_all();
    }
}

/// Connections a forward's listener queues before it accepts them.
const LISTEN_BACKLOG: i32 = 128;

/// A listener on `127.0.0.1:port` only (never a LAN interface), without
/// `SO_REUSEADDR`, which std's `TcpListener::bind` sets: with it, macOS lets a bind
/// to `127.0.0.1:port` succeed while a program of the Mac listens on `*:port` or
/// `[::]:port`, and the more specific listener then takes every connection to
/// localhost — the guest would silently receive what the Mac's own clients send to
/// their service. Without it the bind fails and the forward takes another port. The
/// cost: a port this forward used is free again only once its closed connections
/// leave `TIME_WAIT`, so reopening it at once takes another port too.
fn bind_loopback(port: u16) -> std::io::Result<TcpListener> {
    let socket = Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP))?;
    socket.bind(&SocketAddrV4::new(Ipv4Addr::LOCALHOST, port).into())?;
    socket.listen(LISTEN_BACKLOG)?;
    Ok(socket.into())
}

/// Binds (never listens on) `0.0.0.0:port` and `[::]:port` for as long as a
/// forward holds `127.0.0.1:port`. On macOS a program of the Mac that starts
/// later on `*:port` with `SO_REUSEADDR` (most servers) would bind beside the
/// forward and silently lose every localhost connection to it; with these held,
/// its bind fails with "address in use" and the person sees why. Where the system
/// refuses them (Linux already refuses such a bind), nothing is held.
fn reserve_wildcards(port: u16) -> Vec<Socket> {
    let any4 = SocketAddr::from((Ipv4Addr::UNSPECIFIED, port));
    let any6 = SocketAddr::from((Ipv6Addr::UNSPECIFIED, port));
    [(Domain::IPV4, any4), (Domain::IPV6, any6)]
        .into_iter()
        .filter_map(|(domain, addr)| {
            let socket = Socket::new(domain, Type::STREAM, Some(Protocol::TCP)).ok()?;
            // Beside our own 127.0.0.1 listener, not beside anyone else's.
            socket.set_reuse_address(true).ok()?;
            if domain == Domain::IPV6 {
                socket.set_only_v6(false).ok()?;
            }
            socket.bind(&addr.into()).ok()?;
            Some(socket)
        })
        .collect()
}

fn sanitize_pinned(ports: impl IntoIterator<Item = u16>) -> BTreeSet<u16> {
    let mut set = BTreeSet::new();
    for port in ports {
        if !is_reserved_port(port) {
            set.insert(port);
            if set.len() >= PINNED_PORTS_MAX {
                break;
            }
        }
    }
    set
}

fn normalize_detected(ports: Vec<GuestPort>) -> Vec<GuestPort> {
    let mut by_port: BTreeMap<u16, String> = BTreeMap::new();
    for entry in ports {
        if is_reserved_port(entry.port) {
            continue;
        }
        let proc_name = sanitize_process_name(&entry.process);
        by_port
            .entry(entry.port)
            .and_modify(|existing| {
                if existing.is_empty() && !proc_name.is_empty() {
                    existing.clone_from(&proc_name);
                }
            })
            .or_insert(proc_name);
    }
    by_port
        .into_iter()
        .take(GUEST_PORTS_MAX)
        .map(|(port, process)| GuestPort { port, process })
        .collect()
}

#[cfg(test)]
#[path = "port_forward_tests.rs"]
mod tests;
