//! `DaemonServer`: implements [`anclav_win_bridge::BridgeHandler`] inside WSL2.

use std::fs::{self, OpenOptions};
use std::io;
use std::path::Path;
use std::sync::Mutex;

use anclav_win_bridge::{
    BoxFuture, BridgeError, BridgeHandler, Capabilities, HelloAck, HelloReq, PROTOCOL_VERSION,
    ProjectDirty, RpcError, RpcRequest, StreamKind, StreamStarter, VaultKeyMaterial,
};

use crate::router::RpcRouter;
#[cfg(unix)]
use crate::sockets::{SocketResolver, connect_stream};

const EXPECTED_VAULT_KEY_LEN: usize = 32;

/// Receiver notified when the Windows `notify` watcher marks a 9p project dirty.
pub trait DirtySink: Send + Sync + 'static {
    fn on_dirty(&self, dirty: ProjectDirty);
}

/// Default no-op dirty sink (replaced by the `anclav-sync` trigger in full builds).
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopDirtySink;

impl DirtySink for NoopDirtySink {
    fn on_dirty(&self, _dirty: ProjectDirty) {}
}

/// Probes local Linux capabilities (`/dev/kvm`, `/dev/fuse`, engine version, arch).
pub fn probe_local_capabilities() -> Capabilities {
    let (kvm_available, kvm_reason) = probe_device_rw("/dev/kvm");
    let (fuse_available, _) = probe_device_rw("/dev/fuse");
    let engine_version = fs::read_to_string("/usr/lib/anclav/ENGINE_VERSION")
        .map_or_else(|_| env!("CARGO_PKG_VERSION").to_owned(), |s| s.trim().to_owned());
    Capabilities {
        kvm_available,
        kvm_reason,
        fuse_available,
        engine_version,
        arch: std::env::consts::ARCH.to_owned(),
    }
}

fn probe_device_rw(path: &str) -> (bool, Option<String>) {
    match OpenOptions::new().read(true).write(true).open(Path::new(path)) {
        Ok(_) => (true, None),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            (false, Some(format!("{path} is not present")))
        }
        Err(e) => (false, Some(format!("{path} not accessible: {}", e.kind()))),
    }
}

/// Core daemon state holding the RAM-only vault master key, RPC router, and stream resolver.
pub struct DaemonServer<S, D> {
    router: RpcRouter,
    #[cfg(unix)]
    sockets: S,
    #[cfg(not(unix))]
    _sockets: std::marker::PhantomData<S>,
    dirty: D,
    vault_key: Mutex<Option<VaultKeyMaterial>>,
    capabilities: Capabilities,
}

impl<S, D> std::fmt::Debug for DaemonServer<S, D> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DaemonServer")
            .field("router", &self.router)
            .field("capabilities", &self.capabilities)
            .finish_non_exhaustive()
    }
}

impl<S, D> DaemonServer<S, D> {
    #[cfg(unix)]
    pub fn new(router: RpcRouter, sockets: S, dirty: D, capabilities: Capabilities) -> Self {
        Self {
            router,
            sockets,
            dirty,
            vault_key: Mutex::new(None),
            capabilities,
        }
    }

    #[cfg(not(unix))]
    pub fn new(router: RpcRouter, _sockets: S, dirty: D, capabilities: Capabilities) -> Self {
        Self {
            router,
            _sockets: std::marker::PhantomData,
            dirty,
            vault_key: Mutex::new(None),
            capabilities,
        }
    }

    /// Returns whether the Windows host handed over a master key in RAM.
    pub fn has_vault_key(&self) -> bool {
        self.vault_key
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_some()
    }

    /// Runs `f` with read-only access to the RAM-held vault key without copying it out.
    pub fn with_vault_key<T>(&self, f: impl FnOnce(Option<&VaultKeyMaterial>) -> T) -> T {
        let guard = self
            .vault_key
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        f(guard.as_ref())
    }
}

#[cfg(unix)]
impl<S: SocketResolver, D: DirtySink> BridgeHandler for DaemonServer<S, D> {
    fn on_hello(&self, req: HelloReq) -> BoxFuture<'_, Result<HelloAck, BridgeError>> {
        Box::pin(async move {
            if let Some(ref key) = req.vault_key
                && key.as_bytes().len() != EXPECTED_VAULT_KEY_LEN
            {
                return Err(BridgeError::UnexpectedHandshake);
            }
            *self
                .vault_key
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = req.vault_key;
            Ok(HelloAck {
                protocol: PROTOCOL_VERSION,
                capabilities: self.capabilities.clone(),
                vault_sock_ready: false,
            })
        })
    }

    fn on_rpc(&self, req: RpcRequest) -> BoxFuture<'_, Result<serde_json::Value, RpcError>> {
        Box::pin(async move { self.router.dispatch(req).await })
    }

    fn on_stream(&self, kind: StreamKind) -> BoxFuture<'_, Result<StreamStarter, String>> {
        Box::pin(async move { connect_stream(&self.sockets, kind).await })
    }

    fn on_project_dirty(&self, dirty: ProjectDirty) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            self.dirty.on_dirty(dirty);
        })
    }
}
