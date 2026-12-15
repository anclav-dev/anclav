//! Host-side SSH activity bridge (`ssh.sock` -> `ssh-raw.sock`, ADR 0033).
//!
//! `libkrun` binds guest `vsock:22` to `ssh-raw.sock`, while external clients
//! connect to `ssh.sock`. Each accepted Unix stream updates its own lock-free
//! [`ConnCounters`] on the hot path so multiple idle IDE sessions never sum
//! past the activity threshold.

use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::net::Shutdown;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use anclav_vmm_protocol::SSH_SOCKET;
use anyhow::{Context, Result};

/// Internal `libkrun` vsock endpoint for guest `sshd` (`vsock:22`).
pub const SSH_RAW_SOCKET: &str = "ssh-raw.sock";
/// Client-to-guest write chunks in a 15s window that indicate interactive typing.
pub const SSH_ACTIVE_RX_WRITES: u64 = 4;
/// Client-to-guest bytes in a 15s window that indicate real input/transfer.
pub const SSH_ACTIVE_RX_BYTES: u64 = 512;
/// Guest-to-client bytes in a 15s window that indicate command/agent output.
pub const SSH_ACTIVE_TX_BYTES: u64 = 2048;

const PRIVATE_SOCKET_MODE: u32 = 0o600;
const RELAY_BUF_SIZE: usize = 8 * 1024;

/// Point-in-time reading (or window delta) of one SSH connection's counters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SshSnapshot {
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub rx_writes: u64,
}

impl SshSnapshot {
    /// Computes the non-negative delta from `earlier` to `self`.
    pub const fn delta_since(self, earlier: Self) -> Self {
        Self {
            rx_bytes: self.rx_bytes.saturating_sub(earlier.rx_bytes),
            tx_bytes: self.tx_bytes.saturating_sub(earlier.tx_bytes),
            rx_writes: self.rx_writes.saturating_sub(earlier.rx_writes),
        }
    }
}

/// Lock-free monotonic byte and packet counters for one bridged SSH connection.
#[derive(Debug)]
pub struct ConnCounters {
    id: u64,
    rx_bytes: AtomicU64,
    tx_bytes: AtomicU64,
    rx_writes: AtomicU64,
}

impl ConnCounters {
    const fn new(id: u64) -> Self {
        Self {
            id,
            rx_bytes: AtomicU64::new(0),
            tx_bytes: AtomicU64::new(0),
            rx_writes: AtomicU64::new(0),
        }
    }

    pub const fn id(&self) -> u64 {
        self.id
    }

    /// Captures the current counter totals for this connection.
    pub fn snapshot(&self) -> SshSnapshot {
        SshSnapshot {
            rx_bytes: self.rx_bytes.load(Ordering::Relaxed),
            tx_bytes: self.tx_bytes.load(Ordering::Relaxed),
            rx_writes: self.rx_writes.load(Ordering::Relaxed),
        }
    }

    pub(crate) fn record_rx(&self, bytes: usize) {
        let count = u64::try_from(bytes).unwrap_or(u64::MAX);
        self.rx_bytes.fetch_add(count, Ordering::Relaxed);
        self.rx_writes.fetch_add(1, Ordering::Relaxed);
    }

    pub(crate) fn record_tx(&self, bytes: usize) {
        let count = u64::try_from(bytes).unwrap_or(u64::MAX);
        self.tx_bytes.fetch_add(count, Ordering::Relaxed);
    }
}

/// Per-connection SSH counter registry; zero locks on the I/O hot path.
#[derive(Debug, Default)]
pub struct SshBridgeCounters {
    next_id: AtomicU64,
    conns: Mutex<Vec<Arc<ConnCounters>>>,
}

impl SshBridgeCounters {
    /// Registers a new connection and returns its lock-free counter handle.
    pub fn register(&self) -> Arc<ConnCounters> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let conn = Arc::new(ConnCounters::new(id));
        self.conns
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Arc::clone(&conn));
        conn
    }

    /// Snapshots all tracked connections, then prunes closed ones (`strong_count == 1`).
    pub fn snapshot_and_prune(&self) -> Vec<(u64, SshSnapshot)> {
        let mut guard = self.conns.lock().unwrap_or_else(PoisonError::into_inner);
        let snaps: Vec<(u64, SshSnapshot)> = guard.iter().map(|c| (c.id(), c.snapshot())).collect();
        guard.retain(|c| Arc::strong_count(c) > 1);
        snaps
    }
}

/// Pure 15-second-window classifier for a single bridged SSH connection.
///
/// Ignores idle SSH keepalives (~80 B, 1 pkt/15s) and idle IDE remote
/// heartbeats (~250 B, 1-2 pkts/15s) while catching sparse interactive typing
/// (`rx_writes >= 4` or `rx_bytes >= 512`) and command/agent output (`tx_bytes >= 2048`).
pub const fn is_ssh_active(rx_bytes: u64, tx_bytes: u64, rx_writes: u64) -> bool {
    rx_writes >= SSH_ACTIVE_RX_WRITES || rx_bytes >= SSH_ACTIVE_RX_BYTES || tx_bytes >= SSH_ACTIVE_TX_BYTES
}

/// Removes any stale socket at `path`, binds a fresh listener, and restricts it to `0o600`.
pub fn bind_socket(path: &Path) -> Result<UnixListener> {
    let _ = fs::remove_file(path);
    let listener = UnixListener::bind(path).with_context(|| format!("bind {}", path.display()))?;
    fs::set_permissions(path, fs::Permissions::from_mode(PRIVATE_SOCKET_MODE))
        .with_context(|| format!("chmod 0600 {}", path.display()))?;
    Ok(listener)
}

/// Binds `run_dir/ssh.sock` and spawns the background bridge to `run_dir/ssh-raw.sock`.
pub fn start(run_dir: &Path) -> Result<Arc<SshBridgeCounters>> {
    let listener = bind_socket(&run_dir.join(SSH_SOCKET))?;
    let upstream_path = run_dir.join(SSH_RAW_SOCKET);
    let counters = Arc::new(SshBridgeCounters::default());
    let thread_counters = Arc::clone(&counters);
    std::thread::Builder::new()
        .name("ssh-bridge".into())
        .spawn(move || serve(&listener, &upstream_path, &thread_counters))
        .context("spawn ssh bridge thread")?;
    Ok(counters)
}

/// Accepts SSH client streams on `listener` and relays each to `upstream_path`.
pub fn serve(listener: &UnixListener, upstream_path: &Path, counters: &Arc<SshBridgeCounters>) {
    for conn in listener.incoming().flatten() {
        let upstream: PathBuf = upstream_path.to_path_buf();
        let conn_counters = counters.register();
        let _ = std::thread::Builder::new()
            .name("ssh-bridge-conn".into())
            .spawn(move || relay_conn(conn, &upstream, &conn_counters));
    }
}

fn relay_conn(client: UnixStream, upstream_path: &Path, counters: &Arc<ConnCounters>) {
    let Ok(upstream) = UnixStream::connect(upstream_path) else {
        let _ = client.shutdown(Shutdown::Both);
        return;
    };
    let client = Arc::new(client);
    let upstream = Arc::new(upstream);

    let (rx_client, rx_upstream, rx_counters) =
        (Arc::clone(&client), Arc::clone(&upstream), Arc::clone(counters));
    let Ok(to_guest) = std::thread::Builder::new()
        .name("ssh-bridge-rx".into())
        .spawn(move || {
            let clean_eof = copy_stream(&rx_client, &rx_upstream, |n| rx_counters.record_rx(n));
            if clean_eof {
                let _ = rx_upstream.shutdown(Shutdown::Write);
            } else {
                let _ = rx_upstream.shutdown(Shutdown::Both);
                let _ = rx_client.shutdown(Shutdown::Both);
            }
        })
    else {
        let _ = client.shutdown(Shutdown::Both);
        let _ = upstream.shutdown(Shutdown::Both);
        return;
    };

    let _ = copy_stream(&upstream, &client, |n| counters.record_tx(n));
    let _ = client.shutdown(Shutdown::Both);
    let _ = upstream.shutdown(Shutdown::Both);
    let _ = to_guest.join();
}

/// Copies all bytes from `src` to `dst`, invoking `on_chunk` for every non-empty read.
fn copy_stream(src: &UnixStream, dst: &UnixStream, on_chunk: impl Fn(usize)) -> bool {
    let (mut reader, mut writer) = (src, dst);
    let mut buf = [0u8; RELAY_BUF_SIZE];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => return true,
            Ok(n) => {
                if writer.write_all(&buf[..n]).is_err() {
                    return false;
                }
                on_chunk(n);
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(_) => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn classifier_filters_keepalives_and_ide_heartbeats() {
        assert!(!is_ssh_active(80, 80, 1));
        assert!(!is_ssh_active(250, 400, 2));
        assert!(!is_ssh_active(511, 2047, 3));
    }

    #[test]
    fn classifier_detects_typing_and_agent_output() {
        assert!(is_ssh_active(160, 160, 4));
        assert!(is_ssh_active(512, 0, 1));
        assert!(is_ssh_active(0, 2048, 0));
    }

    #[test]
    fn unix_socket_bridge_round_trip_counts_bytes_and_prunes_closed_conn() {
        let dir = tempfile::tempdir().unwrap();
        let raw_listener = UnixListener::bind(dir.path().join(SSH_RAW_SOCKET)).unwrap();
        let pub_path = dir.path().join(SSH_SOCKET);
        let counters = start(dir.path()).unwrap();
        assert_eq!(
            fs::metadata(&pub_path).unwrap().permissions().mode() & 0o777,
            PRIVATE_SOCKET_MODE
        );

        let server = std::thread::spawn(move || {
            let (mut stream, _) = raw_listener.accept().unwrap();
            let mut got = Vec::new();
            stream.read_to_end(&mut got).unwrap();
            assert_eq!(got, b"hello-over-ssh");
            stream.write_all(b"guest-reply-payload").unwrap();
            let _ = stream.shutdown(Shutdown::Write);
        });

        let mut client = UnixStream::connect(&pub_path).unwrap();
        client.write_all(b"hello-over-ssh").unwrap();
        client.shutdown(Shutdown::Write).unwrap();
        let mut reply = Vec::new();
        client.read_to_end(&mut reply).unwrap();
        assert_eq!(reply, b"guest-reply-payload");
        server.join().unwrap();

        let expected_rx = u64::try_from(b"hello-over-ssh".len()).unwrap();
        let expected_tx = u64::try_from(b"guest-reply-payload".len()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        let snap = loop {
            let snaps = counters.snapshot_and_prune();
            if let Some((_, s)) = snaps.first().copied()
                && s.tx_bytes >= expected_tx
            {
                break s;
            }
            assert!(Instant::now() < deadline, "bridge counters did not settle");
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!((snap.rx_bytes, snap.tx_bytes), (expected_rx, expected_tx));
        assert!(snap.rx_writes >= 1);
    }
}
