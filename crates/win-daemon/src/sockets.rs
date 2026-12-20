//! Unix-socket & loopback stream connectors inside the WSL2 `anclav-engine`.

use std::fs;
use std::io;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anclav_vmm_protocol::{SSH_SOCKET, VIEW_SOCKET};
use anclav_win_bridge::{BridgeStream, StreamKind, StreamStarter};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpStream, UnixStream};

const PUMP_CHUNK: usize = 64 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Resolves guest/machine endpoints inside WSL2 for incoming [`StreamKind`] requests.
pub trait SocketResolver: Send + Sync + 'static {
    fn view_socket(&self, profile_id: &str) -> Result<PathBuf, String>;
    fn ssh_socket(&self, profile_id: &str) -> Result<PathBuf, String>;
    fn port_forward_addr(&self, profile_id: &str, guest_port: u16) -> Result<SocketAddr, String>;
}

/// Default resolver mapping `<run_root>/<profile_id>/{view.sock,ssh.sock}`.
#[derive(Debug, Clone)]
pub struct RunDirSocketResolver {
    run_root: PathBuf,
}

impl RunDirSocketResolver {
    pub fn new(run_root: PathBuf) -> Self {
        Self { run_root }
    }

    fn resolve_socket(&self, profile_id: &str, file: &str) -> Result<PathBuf, String> {
        validate_profile_id(profile_id)?;
        reject_symlink(&self.run_root)?;
        let dir = self.run_root.join(profile_id);
        reject_symlink(&dir)?;
        let sock = dir.join(file);
        reject_symlink(&sock)?;
        Ok(sock)
    }
}

impl SocketResolver for RunDirSocketResolver {
    fn view_socket(&self, profile_id: &str) -> Result<PathBuf, String> {
        self.resolve_socket(profile_id, VIEW_SOCKET)
    }

    fn ssh_socket(&self, profile_id: &str) -> Result<PathBuf, String> {
        self.resolve_socket(profile_id, SSH_SOCKET)
    }

    fn port_forward_addr(&self, profile_id: &str, _guest_port: u16) -> Result<SocketAddr, String> {
        validate_profile_id(profile_id)?;
        Err("port forward mapping is not bound for this profile".into())
    }
}

fn reject_symlink(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => {
            Err(format!("refusing symlink at {}", path.display()))
        }
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("cannot inspect {}: {}", path.display(), e.kind())),
    }
}

/// Rejects path traversal or unexpected characters in `profile_id`.
pub fn validate_profile_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > 128 || id.starts_with('.') || id.starts_with('-') {
        return Err("invalid profile_id".into());
    }
    if !id
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err("invalid profile_id".into());
    }
    Ok(())
}

/// Connects to the target Unix socket or loopback port *before* returning a
/// [`StreamStarter`], so errors are reported cleanly in `StreamOpened(ok: false)`.
pub async fn connect_stream<S: SocketResolver>(
    resolver: &S,
    kind: StreamKind,
) -> Result<StreamStarter, String> {
    match kind {
        StreamKind::View { profile_id } => {
            let path = resolver.view_socket(&profile_id)?;
            let sock = tokio::time::timeout(CONNECT_TIMEOUT, UnixStream::connect(&path))
                .await
                .map_err(|_| format!("timed out connecting to {}", path.display()))?
                .map_err(|e| format!("view socket {}: {e}", path.display()))?;
            Ok(Box::new(move |bridge| {
                tokio::spawn(pump_duplex(sock, bridge));
            }))
        }
        StreamKind::Ssh { profile_id } => {
            let path = resolver.ssh_socket(&profile_id)?;
            let sock = tokio::time::timeout(CONNECT_TIMEOUT, UnixStream::connect(&path))
                .await
                .map_err(|_| format!("timed out connecting to {}", path.display()))?
                .map_err(|e| format!("ssh socket {}: {e}", path.display()))?;
            Ok(Box::new(move |bridge| {
                tokio::spawn(pump_duplex(sock, bridge));
            }))
        }
        StreamKind::PortForward {
            profile_id,
            guest_port,
        } => {
            let addr = resolver.port_forward_addr(&profile_id, guest_port)?;
            if !addr.ip().is_loopback() {
                return Err("port forward target must be loopback".into());
            }
            let sock = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(addr))
                .await
                .map_err(|_| format!("timed out connecting to {addr}"))?
                .map_err(|e| format!("port forward {addr}: {e}"))?;
            let _ = sock.set_nodelay(true);
            Ok(Box::new(move |bridge| {
                tokio::spawn(pump_duplex(sock, bridge));
            }))
        }
    }
}

/// Concurrent half-duplex pump: reading from the socket and writing to the socket
/// run in parallel tasks so half-close (EOF in one direction) never truncates
/// in-flight replies and slow writes never stall draining the bridge queue.
async fn pump_duplex<T>(stream: T, bridge: BridgeStream)
where
    T: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (mut rd, mut wr) = tokio::io::split(stream);
    let (mut bridge_rx, bridge_tx) = bridge.into_split();

    let to_sock = tokio::spawn(async move {
        while let Some(bytes) = bridge_rx.recv().await {
            if wr.write_all(&bytes).await.is_err() {
                break;
            }
        }
        let _ = wr.shutdown().await;
    });

    let mut buf = vec![0u8; PUMP_CHUNK];
    loop {
        match rd.read(&mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if bridge_tx.send(buf[..n].to_vec()).await.is_err() {
                    break;
                }
            }
        }
    }
    bridge_tx.close(None).await;
    let _ = to_sock.await;
}
