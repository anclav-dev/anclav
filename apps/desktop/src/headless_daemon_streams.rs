//! Socket bridging, symlink verification, viewer lease acquisition, and
//! local capability probes for `headless_daemon`.

use std::fs::{self, OpenOptions};
use std::future::Future;
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anclav_app::{MachineRuntime, ProfileStore, SshKeys};
use anclav_domain::ProfileId;
use anclav_win_bridge::{
    BridgeStream, BridgeStreamRead, Capabilities, RpcError, StreamKind, StreamStarter,
};
use serde_json::{Value, json};
use tauri::Manager;
use tauri::test::MockRuntime;
use tokio::io::{AsyncReadExt, AsyncWriteExt, WriteHalf};
use tokio::net::UnixStream;
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::Shared;

const SOCKET_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const DRAIN_TIMEOUT: Duration = Duration::from_secs(3);
const HALF_CLOSE_IDLE_TIMEOUT: Duration = Duration::from_secs(60);
const PUMP_CHUNK: usize = 64 * 1024;
const MAX_PRIVATE_KEY_BYTES: usize = 16 * 1024;
const MAX_PRIVATE_KEY_BYTES_U64: u64 = 16 * 1024;

struct AbortOnDrop<T>(JoinHandle<T>);
impl<T> AbortOnDrop<T> {
    fn abort(&self) { self.0.abort(); }
}
impl<T> Drop for AbortOnDrop<T> {
    fn drop(&mut self) { self.0.abort(); }
}

async fn wait_true(rx: &mut watch::Receiver<bool>) {
    while !*rx.borrow_and_update() && rx.changed().await.is_ok() {}
}

async fn connect_run_socket(
    handle: &tauri::AppHandle<MockRuntime>,
    profile_id: &str,
    view: bool,
) -> Result<(ProfileId, UnixStream), String> {
    let id = ProfileId::try_from(profile_id).map_err(|e| e.to_string())?;
    let (path, runs_root) = {
        let shared = handle.state::<Shared>();
        let sock = if view {
            shared.core.runtime.view_socket(&id)
        } else {
            shared.core.runtime.ssh_socket(&id)
        };
        (sock, shared.core.layout.runs())
    };
    verify_socket_path(&path, &runs_root)?;
    let sock = tokio::time::timeout(SOCKET_CONNECT_TIMEOUT, UnixStream::connect(&path))
        .await
        .map_err(|_| format!("socket connect timeout: {}", path.display()))?
        .map_err(|e| format!("socket {}: {e}", path.display()))?;
    Ok((id, sock))
}

pub(super) async fn open_stream(
    handle: &tauri::AppHandle<MockRuntime>,
    kind: StreamKind,
) -> Result<StreamStarter, String> {
    match kind {
        StreamKind::View { profile_id } => {
            let (id, sock) = connect_run_socket(handle, &profile_id, true).await?;
            let lease = handle.state::<Shared>().viewer_leases.acquire_app(handle, id);
            Ok(Box::new(move |bridge| {
                tokio::spawn(async move {
                    let _keep_lease = lease;
                    pump_duplex(sock, bridge).await;
                });
            }) as StreamStarter)
        }
        StreamKind::Ssh { profile_id } => {
            let (_id, sock) = connect_run_socket(handle, &profile_id, false).await?;
            Ok(Box::new(move |bridge| {
                tokio::spawn(pump_duplex(sock, bridge));
            }) as StreamStarter)
        }
        StreamKind::PortForward { profile_id, guest_port } => {
            let id = ProfileId::try_from(profile_id.as_str()).map_err(|e| e.to_string())?;
            let h = handle.clone();
            let host_port = tokio::task::spawn_blocking(move || {
                h.state::<Shared>().core.runtime.port_open(&id, guest_port).map_err(|e| e.to_string())
            })
            .await
            .map_err(|e| format!("port_open join: {e}"))??;
            let addr = std::net::SocketAddr::from(([127, 0, 0, 1], host_port));
            let sock = tokio::time::timeout(SOCKET_CONNECT_TIMEOUT, tokio::net::TcpStream::connect(addr))
                .await
                .map_err(|_| format!("port forward connect timeout ({addr})"))?
                .map_err(|e| format!("port forward connect ({addr}): {e}"))?;
            let _ = sock.set_nodelay(true);
            Ok(Box::new(move |bridge| {
                tokio::spawn(pump_duplex(sock, bridge));
            }) as StreamStarter)
        }
    }
}

pub(super) fn verify_socket_path(path: &Path, runs_root: &Path) -> Result<(), String> {
    if path.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return Err(format!("refusing parent traversal in {}", path.display()));
    }
    if !path.starts_with(runs_root) {
        return Err(format!("socket path {} escapes runs root {}", path.display(), runs_root.display()));
    }
    let mut cursor = Some(path);
    while let Some(current) = cursor {
        reject_symlink(current)?;
        if current == runs_root { break; }
        cursor = current.parent();
    }
    Ok(())
}

fn reject_symlink(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(format!("refusing symlink at {}", path.display())),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("cannot inspect {}: {}", path.display(), e.kind())),
    }
}

/// Builds the internal Windows SSH sync bundle (`__win_ssh_sync_bundle`) with
/// per-profile SSH identity metadata and optional `id_ed25519` PEM material.
/// Refuses when the RAM master key is not unlocked.
pub(super) fn build_win_ssh_sync_bundle(
    handle: &tauri::AppHandle<MockRuntime>,
) -> Result<Value, RpcError> {
    build_win_ssh_sync_bundle_from_core(&handle.state::<Shared>().core)
}

fn build_win_ssh_sync_bundle_from_core(core: &crate::core::Core) -> Result<Value, RpcError> {
    if !core.vault.is_ram_master_key() {
        return Err(RpcError { kind: "refused".into(), code: "vault_locked".into(), params: json!({ "detail": "vault is locked" }) });
    }
    let profiles = core.profiles.list().map_err(|e| RpcError {
        kind: "failed".into(), code: "internal".into(), params: json!({ "detail": e.to_string() }),
    })?;
    let mut entries = Vec::with_capacity(profiles.len());
    for profile in profiles {
        let profile_dir = core.layout.profile(&profile.id);
        let key_path = profile_dir.join("id_ed25519");
        let private_key_pem = if reject_symlink(&profile_dir).is_ok() {
            if matches!(fs::symlink_metadata(&key_path), Err(e) if e.kind() == io::ErrorKind::NotFound) {
                let _ = core.keys.ensure(&profile.id);
            }
            read_private_key_pem(&key_path)
        } else {
            None
        };
        let identity = core
            .runtime
            .reported_status_for(&profile)
            .ok()
            .map_or_else(|| profile.device.identity(), |status| status.identity(&profile));
        let effective_user = if profile.is_direct_host() {
            profile
                .location
                .server()
                .and_then(|sid| core.servers().get(sid).ok())
                .map_or_else(|| identity.user.as_str().to_owned(), |s| s.user.as_str().to_owned())
        } else {
            identity.user.as_str().to_owned()
        };
        entries.push(json!({
            "id": profile.id.as_str(), "user": effective_user,
            "hostname": identity.hostname.as_str(), "machineId": identity.machine_id.as_str(),
            "isLocal": profile.location.is_local(), "isDirectHost": profile.is_direct_host(),
            "privateKeyPem": private_key_pem,
        }));
    }
    Ok(json!({ "profiles": entries }))
}

fn read_private_key_pem(path: &Path) -> Option<String> {
    let lmeta = fs::symlink_metadata(path).ok()?;
    if lmeta.file_type().is_symlink() || !lmeta.file_type().is_file() || lmeta.len() > MAX_PRIVATE_KEY_BYTES_U64 {
        return None;
    }
    let file = OpenOptions::new().read(true).open(path).ok()?;
    let fmeta = file.metadata().ok()?;
    if !fmeta.file_type().is_file()
        || fmeta.len() > MAX_PRIVATE_KEY_BYTES_U64
        || fmeta.dev() != lmeta.dev()
        || fmeta.ino() != lmeta.ino()
    {
        return None;
    }
    let mut buf = Vec::new();
    file.take(MAX_PRIVATE_KEY_BYTES_U64 + 1).read_to_end(&mut buf).ok()?;
    (buf.len() <= MAX_PRIVATE_KEY_BYTES)
        .then_some(buf)
        .and_then(|b| String::from_utf8(b).ok())
}

pub(super) fn probe_local_capabilities() -> Capabilities {
    let (kvm_available, kvm_reason) = probe_device_rw("/dev/kvm");
    let (fuse_available, _) = probe_device_rw("/dev/fuse");
    let engine_version = fs::read_to_string("/usr/lib/anclav/ENGINE_VERSION")
        .map_or_else(|_| env!("CARGO_PKG_VERSION").to_owned(), |s| s.trim().to_owned());
    Capabilities {
        kvm_available, kvm_reason, fuse_available, engine_version,
        arch: std::env::consts::ARCH.to_owned(),
    }
}

fn probe_device_rw(path: &str) -> (bool, Option<String>) {
    match OpenOptions::new().read(true).write(true).open(Path::new(path)) {
        Ok(_) => (true, None),
        Err(e) if e.kind() == io::ErrorKind::NotFound => (false, Some(format!("{path} is not present"))),
        Err(e) => (false, Some(format!("{path} not accessible: {}", e.kind()))),
    }
}

enum IdleOutcome<T> {
    Ready(T),
    Stopped,
    TimedOut,
}

async fn await_with_half_close_idle<F: Future>(
    fut: F,
    stop: &mut watch::Receiver<bool>,
    local_eof: &mut watch::Receiver<bool>,
    idle_timeout: Duration,
) -> IdleOutcome<F::Output> {
    tokio::pin!(fut);
    if !*local_eof.borrow_and_update() {
        tokio::select! {
            biased;
            () = wait_true(stop) => return IdleOutcome::Stopped,
            res = &mut fut => return IdleOutcome::Ready(res),
            () = wait_true(local_eof) => {}
        }
    }
    tokio::select! {
        biased;
        () = wait_true(stop) => IdleOutcome::Stopped,
        res = &mut fut => IdleOutcome::Ready(res),
        () = tokio::time::sleep(idle_timeout) => IdleOutcome::TimedOut,
    }
}

fn spawn_bridge_to_sock<T: tokio::io::AsyncWrite + Unpin + Send + 'static>(
    mut bridge_rx: BridgeStreamRead,
    mut wr: WriteHalf<T>,
    mut stop_wr: watch::Receiver<bool>,
    mut local_eof_rx: watch::Receiver<bool>,
    peer_half_closed: Arc<AtomicBool>,
    idle_timeout: Duration,
) -> AbortOnDrop<bool> {
    AbortOnDrop(tokio::spawn(async move {
        let mut peer_closed = true;
        loop {
            let next = await_with_half_close_idle(
                bridge_rx.recv(), &mut stop_wr, &mut local_eof_rx, idle_timeout,
            ).await;
            match next {
                IdleOutcome::Stopped | IdleOutcome::TimedOut => { peer_closed = false; break; }
                IdleOutcome::Ready(Some(bytes)) => {
                    let wrote = await_with_half_close_idle(
                        wr.write_all(&bytes), &mut stop_wr, &mut local_eof_rx, idle_timeout,
                    ).await;
                    if !matches!(wrote, IdleOutcome::Ready(Ok(()))) {
                        peer_closed = false;
                        break;
                    }
                }
                IdleOutcome::Ready(None) => {
                    let half = bridge_rx.is_half_closed();
                    tokio::select! {
                        () = wait_true(&mut stop_wr) => {}
                        _ = wr.shutdown() => {}
                    }
                    if half {
                        peer_half_closed.store(true, Ordering::Release);
                        if *local_eof_rx.borrow_and_update() { return true; }
                        return tokio::select! {
                            () = wait_true(&mut stop_wr) => false,
                            () = wait_true(&mut local_eof_rx) => true,
                            () = bridge_rx.wait_closed() => true,
                        };
                    }
                    break;
                }
            }
        }
        tokio::select! {
            () = wait_true(&mut stop_wr) => {}
            _ = wr.shutdown() => {}
        }
        peer_closed
    }))
}

async fn pump_duplex<T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static>(
    stream: T,
    bridge: BridgeStream,
) {
    pump_duplex_with_idle(stream, bridge, HALF_CLOSE_IDLE_TIMEOUT).await;
}

async fn pump_duplex_with_idle<
    T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
>(
    stream: T,
    bridge: BridgeStream,
    idle_timeout: Duration,
) {
    let (mut rd, wr) = tokio::io::split(stream);
    let (bridge_rx, bridge_tx) = bridge.into_split();
    let (stop_tx, stop_rx) = watch::channel(false);
    let (local_eof_tx, local_eof_rx) = watch::channel(false);
    let peer_half_closed = Arc::new(AtomicBool::new(false));
    let mut to_sock = spawn_bridge_to_sock(
        bridge_rx, wr, stop_rx, local_eof_rx, Arc::clone(&peer_half_closed), idle_timeout,
    );
    let mut bridge_tx = Some(bridge_tx);

    let mut buf = vec![0u8; PUMP_CHUNK];
    let mut to_sock_done = false;
    let mut local_eof = false;
    loop {
        let next = tokio::select! {
            res = &mut to_sock.0, if !to_sock_done => {
                to_sock_done = true;
                if matches!(res, Ok(true) | Err(_)) { break; }
                continue;
            }
            res = rd.read(&mut buf) => res,
        };
        match next {
            Ok(0) => {
                local_eof = true;
                break;
            }
            Err(_) => break,
            Ok(n) => {
                let Some(tx) = bridge_tx.as_ref() else { break; };
                let send_ok = loop {
                    tokio::select! {
                        res = &mut to_sock.0, if !to_sock_done => {
                            to_sock_done = true;
                            if matches!(res, Ok(true) | Err(_)) { break false; }
                        }
                        res = tx.send(buf[..n].to_vec()) => break res.is_ok(),
                    }
                };
                if !send_ok { break; }
            }
        }
    }
    if local_eof {
        let _ = local_eof_tx.send(true);
    }
    let keep_open = local_eof && !to_sock_done && !peer_half_closed.load(Ordering::Acquire);
    if keep_open {
        if let Some(tx) = bridge_tx.as_ref() {
            let _ = tx.half_close().await;
        }
    } else if let Some(tx) = bridge_tx.take() {
        tx.close(None).await;
    }
    if !to_sock_done {
        if keep_open {
            let _ = (&mut to_sock.0).await;
        } else if tokio::time::timeout(DRAIN_TIMEOUT, &mut to_sock.0).await.is_err() {
            let _ = stop_tx.send(true);
            to_sock.abort();
        }
    }
    if let Some(tx) = bridge_tx.take() {
        tx.close(None).await;
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
#[path = "headless_daemon_streams_tests.rs"]
mod tests;
