//! Windows loopback port-forwarding and VNC WebSocket bridge orchestration.
//!
//! Tracks active `127.0.0.1:<local_port>` listeners by `(profile_id, guest_port)`
//! so repeated `port_open` / `open_forwarded_port` calls reuse the existing
//! listener instead of leaking handles, and `port_close` / `delete_profile`
//! tears down the listener cleanly.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::{Arc, PoisonError};
use std::time::Duration;

use anclav_win_bridge::{BridgeClient, StreamKind};
use anclav_win_host::{LoopbackForwardHandle, WinShellError, start_loopback_forward, start_view_ws};
use serde::Serialize;
use serde_json::json;

use crate::win_app::WinAppState;
use crate::win_app::os_ops::open_url_sta;

const PORT_CLOSE_ROLLBACK_TIMEOUT: Duration = Duration::from_secs(2);

/// Active Windows loopback forward together with the WSL2 port it targets.
#[derive(Debug)]
pub struct ActiveForward { pub handle: LoopbackForwardHandle, pub wsl_port: u16 }

/// Per-key and per-profile loopback forward registry protected by a single mutex.
#[derive(Debug, Default)]
pub struct ForwardRegistry {
    pub active: HashMap<(String, u16), ActiveForward>,
    pub close_epochs: HashMap<(String, u16), u64>,
    pub open_epochs: HashMap<(String, u16), u64>,
    pub profile_close_epochs: HashMap<String, u64>,
    pub clear_epoch: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ForwardEpochSnapshot { key: u64, profile: u64, clear: u64 }

#[derive(Debug)]
pub(crate) enum CommitForwardOutcome {
    Inserted(u16),
    Replaced { local_port: u16, stale: LoopbackForwardHandle },
    Reused { existing_port: u16, extra: LoopbackForwardHandle },
    DaemonStale(LoopbackForwardHandle),
    ClosedWhileOpening(LoopbackForwardHandle),
}

impl ForwardRegistry {
    pub(crate) fn snapshot_epochs(&self, key: &(String, u16)) -> ForwardEpochSnapshot {
        ForwardEpochSnapshot {
            key: self.close_epochs.get(key).copied().unwrap_or(0),
            profile: self.profile_close_epochs.get(&key.0).copied().unwrap_or(0),
            clear: self.clear_epoch,
        }
    }
    pub(crate) fn begin_open(&mut self, key: &(String, u16)) -> (ForwardEpochSnapshot, u64) {
        let snap = self.snapshot_epochs(key);
        let entry = self.open_epochs.entry(key.clone()).or_insert(0);
        *entry = entry.wrapping_add(1);
        (snap, *entry)
    }
    pub(crate) fn is_latest_open(&self, key: &(String, u16), open_epoch: u64) -> bool {
        self.open_epochs.get(key).copied() == Some(open_epoch)
    }
    pub(crate) fn is_close_stale(&self, key: &(String, u16), snap: ForwardEpochSnapshot) -> bool {
        self.clear_epoch != snap.clear
            || self.profile_close_epochs.get(&key.0).copied().unwrap_or(0) != snap.profile
            || self.close_epochs.get(key).copied().unwrap_or(0) != snap.key
    }

    /// Returns `(local_port, wsl_port)` of a live forward for `key`, evicting and
    /// closing any handle whose listener task has already finished.
    pub(crate) fn live_entry(&mut self, key: &(String, u16)) -> Option<(u16, u16)> {
        if let Some(existing) = self.active.get(key) {
            if !existing.handle.is_finished() { return Some((existing.handle.port(), existing.wsl_port)); }
            if let Some(dead) = self.active.remove(key) { dead.handle.close(); }
        }
        None
    }

    pub(crate) fn commit_forward(
        &mut self, key: (String, u16), entry: ActiveForward,
        snap: ForwardEpochSnapshot, open_epoch: u64, daemon_stale: bool,
    ) -> CommitForwardOutcome {
        if daemon_stale { return CommitForwardOutcome::DaemonStale(entry.handle); }
        let close_stale = self.is_close_stale(&key, snap);
        if let Some((existing_port, existing_wsl)) = self.live_entry(&key) {
            if existing_wsl != entry.wsl_port && !close_stale && self.is_latest_open(&key, open_epoch) {
                let local_port = entry.handle.port();
                return match self.active.insert(key, entry) {
                    Some(old) => CommitForwardOutcome::Replaced { local_port, stale: old.handle },
                    None => CommitForwardOutcome::Inserted(local_port),
                };
            }
            return CommitForwardOutcome::Reused { existing_port, extra: entry.handle };
        }
        if close_stale { return CommitForwardOutcome::ClosedWhileOpening(entry.handle); }
        let port = entry.handle.port();
        self.active.insert(key, entry);
        CommitForwardOutcome::Inserted(port)
    }

    pub(crate) fn mark_closed(&mut self, key: (String, u16)) -> Option<LoopbackForwardHandle> {
        let removed = self.active.remove(&key).map(|e| e.handle);
        let entry = self.close_epochs.entry(key).or_insert(0);
        *entry = entry.wrapping_add(1);
        removed
    }

    pub(crate) fn mark_profile_closed(&mut self, profile_id: &str) -> Vec<LoopbackForwardHandle> {
        let pe = self.profile_close_epochs.entry(profile_id.to_owned()).or_insert(0);
        *pe = pe.wrapping_add(1);
        let keys: Vec<(String, u16)> = self.active.keys().filter(|(pid, _)| pid == profile_id).cloned().collect();
        keys.into_iter().filter_map(|k| self.mark_closed(k)).collect()
    }

    /// Closes active forwards for `profile_id` whose `guest_port` is absent from `open_guest_ports`.
    pub(crate) fn reconcile_profile_ports(&mut self, profile_id: &str, open_guest_ports: &HashSet<u16>) -> Vec<LoopbackForwardHandle> {
        let stale: Vec<(String, u16)> = self.active.keys()
            .filter(|(pid, gp)| pid == profile_id && !open_guest_ports.contains(gp)).cloned().collect();
        stale.into_iter().filter_map(|k| self.mark_closed(k)).collect()
    }

    pub(crate) fn reconcile_running_profiles(&mut self, live_profiles: &HashSet<&str>) -> Vec<LoopbackForwardHandle> {
        let gone: HashSet<String> = self.active.keys()
            .filter(|(pid, _)| !live_profiles.contains(pid.as_str())).map(|(pid, _)| pid.clone()).collect();
        gone.into_iter().flat_map(|pid| self.mark_profile_closed(&pid)).collect()
    }

    pub(crate) fn clear_all(&mut self) -> Vec<LoopbackForwardHandle> {
        self.clear_epoch = self.clear_epoch.wrapping_add(1);
        self.close_epochs.clear();
        self.open_epochs.clear();
        self.profile_close_epochs.clear();
        self.active.drain().map(|(_, e)| e.handle).collect()
    }
}

fn close_handles(handles: Vec<LoopbackForwardHandle>) { for f in handles { f.close(); } }

impl WinAppState {
    pub fn close_all_forwards(&self) { close_handles(self.forwards.lock().unwrap_or_else(PoisonError::into_inner).clear_all()); }
    pub fn close_forwards_for(&self, profile_id: &str) {
        close_handles(self.forwards.lock().unwrap_or_else(PoisonError::into_inner).mark_profile_closed(profile_id));
    }
    pub(crate) fn reconcile_profile_ports(&self, profile_id: &str, open_guest_ports: &HashSet<u16>) {
        close_handles(self.forwards.lock().unwrap_or_else(PoisonError::into_inner).reconcile_profile_ports(profile_id, open_guest_ports));
    }
    pub(crate) fn close_forwards_not_in(&self, live_profiles: &HashSet<&str>) {
        close_handles(self.forwards.lock().unwrap_or_else(PoisonError::into_inner).reconcile_running_profiles(live_profiles));
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ViewWsInfo { pub url: String, pub local: bool }

/// Opens a loopback WebSocket bridge to the profile's VNC socket in WSL2.
pub(crate) async fn open_view_ws(state: &WinAppState, profile_id: Option<String>) -> Result<ViewWsInfo, WinShellError> {
    let id = profile_id.ok_or_else(|| WinShellError::failed("missing_profile", "profile_id required"))?;
    let view_epoch = state.shell.snapshot_view_epoch(&id);
    let local = state.shell.daemon_call("list_profiles".into(), json!({}), vec![]).await.ok().and_then(|v| {
        v.as_array()?.iter().find(|p| p["id"].as_str() == Some(id.as_str()))
            .and_then(|p| p["location"].as_str().map(|loc| loc == "local"))
    }).unwrap_or(true);
    let client = state.shell.client().ok_or_else(|| WinShellError::failed("engine_not_ready", "WSL2 engine is not running"))?;
    let stream = client.open_stream(StreamKind::View { profile_id: id.clone() }).await.map_err(WinShellError::from_bridge)?;
    let (url, handle) = start_view_ws(stream).await.map_err(|e| WinShellError::failed("view_ws_failed", e.to_string()))?;
    if !state.shell.track_view_if_client(id, handle, &client, view_epoch) {
        return Err(if state.shell.client().is_some_and(|cur| Arc::ptr_eq(&cur, &client)) {
            WinShellError::failed("view_closed", "view closed while opening")
        } else {
            WinShellError::failed("engine_disconnected", "WSL2 engine reconnected")
        });
    }
    Ok(ViewWsInfo { url, local })
}

async fn rollback_daemon_port_close(client: &BridgeClient, id: &str, guest_port: u16) {
    let call = client.call("port_close", json!({ "id": id, "guestPort": guest_port }), vec![]);
    let _ = tokio::time::timeout(PORT_CLOSE_ROLLBACK_TIMEOUT, call).await;
}

fn is_daemon_stale(state: &WinAppState, epoch: u64, client: &Arc<BridgeClient>) -> bool {
    state.daemon_epoch.load(Ordering::Acquire) != epoch
        || !state.shell.client().is_some_and(|cur| Arc::ptr_eq(&cur, client))
}

/// Ensures `(id, guest_port)` is open on `anclav-daemon` and returns a live Windows
/// loopback port forwarding to the current WSL2 `wsl_port`.
pub(crate) async fn ensure_port_forward(state: &WinAppState, id: &str, guest_port: u16) -> Result<u16, WinShellError> {
    let key = (id.to_owned(), guest_port);
    let (epoch, snap, open_epoch, client) = {
        let mut reg = state.forwards.lock().unwrap_or_else(PoisonError::into_inner);
        let client = state.shell.client().ok_or_else(|| WinShellError::failed("engine_not_ready", "WSL2 engine is not running"))?;
        let (epoch, (snap, open_epoch)) = (state.daemon_epoch.load(Ordering::Acquire), reg.begin_open(&key));
        (epoch, snap, open_epoch, client)
    };

    let raw_port = client.call("port_open", json!({ "id": id, "guestPort": guest_port }), vec![])
        .await.map_err(WinShellError::from_bridge)?;
    let wsl_port = raw_port.as_u64().and_then(|p| u16::try_from(p).ok()).filter(|&p| p > 0)
        .ok_or_else(|| WinShellError::failed("port_open_invalid", "invalid port returned by daemon"))?;

    let (stale_handle, closed_early) = {
        let mut reg = state.forwards.lock().unwrap_or_else(PoisonError::into_inner);
        if is_daemon_stale(state, epoch, &client) { return Err(WinShellError::failed("engine_disconnected", "WSL2 engine reconnected")); }
        if let Some((local_port, cur_wsl_port)) = reg.live_entry(&key) {
            if cur_wsl_port == wsl_port || reg.is_close_stale(&key, snap) || !reg.is_latest_open(&key, open_epoch) {
                return Ok(local_port);
            }
            (reg.active.remove(&key).map(|e| e.handle), None)
        } else {
            (None, reg.is_close_stale(&key, snap).then(|| reg.is_latest_open(&key, open_epoch)))
        }
    };
    if let Some(old) = stale_handle { old.close(); }
    if let Some(should_rollback) = closed_early {
        if should_rollback { rollback_daemon_port_close(&client, id, guest_port).await; }
        return Err(WinShellError::failed("port_closed", "port forward closed while opening"));
    }

    let kind = StreamKind::PortForward { profile_id: id.to_owned(), guest_port };
    let handle = match start_loopback_forward(Arc::clone(&client), kind).await {
        Ok(h) => h,
        Err(e) => {
            let should_rollback = {
                let reg = state.forwards.lock().unwrap_or_else(PoisonError::into_inner);
                !is_daemon_stale(state, epoch, &client) && reg.is_latest_open(&key, open_epoch)
                    && reg.active.get(&key).is_none_or(|e| e.handle.is_finished())
            };
            if should_rollback { rollback_daemon_port_close(&client, id, guest_port).await; }
            return Err(WinShellError::failed("port_forward_failed", e.to_string()));
        }
    };

    let (outcome, rollback_allowed) = {
        let mut reg = state.forwards.lock().unwrap_or_else(PoisonError::into_inner);
        let (daemon_stale, latest_open) = (is_daemon_stale(state, epoch, &client), reg.is_latest_open(&key, open_epoch));
        (reg.commit_forward(key, ActiveForward { handle, wsl_port }, snap, open_epoch, daemon_stale), latest_open)
    };
    match outcome {
        CommitForwardOutcome::Inserted(local_port) => Ok(local_port),
        CommitForwardOutcome::Replaced { local_port, stale } => { stale.close(); Ok(local_port) }
        CommitForwardOutcome::Reused { existing_port, extra } => { extra.close(); Ok(existing_port) }
        CommitForwardOutcome::DaemonStale(expired) => { expired.close(); Err(WinShellError::failed("engine_disconnected", "WSL2 engine reconnected")) }
        CommitForwardOutcome::ClosedWhileOpening(expired) => {
            expired.close();
            if rollback_allowed { rollback_daemon_port_close(&client, id, guest_port).await; }
            Err(WinShellError::failed("port_closed", "port forward closed while opening"))
        }
    }
}

/// Ensures `(id, guest_port)` is forwarded on `127.0.0.1` and launches the URL in the default Windows browser.
pub(crate) async fn open_port_in_browser(state: &WinAppState, id: &str, guest_port: u16) -> Result<u16, WinShellError> {
    let local_port = ensure_port_forward(state, id, guest_port).await?;
    open_url_sta(format!("http://127.0.0.1:{local_port}")).await?;
    Ok(local_port)
}

/// Closes and removes the Windows loopback forward for `(id, guest_port)` and forwards `port_close` to `anclav-daemon`.
pub(crate) async fn close_port_forward(state: &WinAppState, id: &str, guest_port: u16) -> Result<(), WinShellError> {
    let removed = state.forwards.lock().unwrap_or_else(PoisonError::into_inner).mark_closed((id.to_owned(), guest_port));
    if let Some(handle) = removed { handle.close(); }
    state.shell.daemon_call("port_close".into(), json!({ "id": id, "guestPort": guest_port }), vec![]).await?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use anclav_win_bridge::{
        BoxFuture, BridgeError, BridgeHandler, Capabilities, HelloAck, HelloReq, PROTOCOL_VERSION,
        ProjectDirty, RpcError, RpcRequest, StreamStarter, serve,
    };
    use tokio::sync::mpsc;

    struct NoopHandler;
    impl BridgeHandler for NoopHandler {
        fn on_hello(&self, _req: HelloReq) -> BoxFuture<'_, Result<HelloAck, BridgeError>> {
            let capabilities = Capabilities { kvm_available: false, kvm_reason: None, fuse_available: false, engine_version: "test".into(), arch: "x86_64".into() };
            Box::pin(async move { Ok(HelloAck { protocol: PROTOCOL_VERSION, capabilities, vault_sock_ready: false }) })
        }
        fn on_rpc(&self, _req: RpcRequest) -> BoxFuture<'_, Result<serde_json::Value, RpcError>> { Box::pin(async { Ok(json!({})) }) }
        fn on_stream(&self, _kind: StreamKind) -> BoxFuture<'_, Result<StreamStarter, String>> { Box::pin(async { Ok(Box::new(|_s| {}) as StreamStarter) }) }
        fn on_project_dirty(&self, _dirty: ProjectDirty) -> BoxFuture<'_, ()> { Box::pin(async {}) }
    }

    async fn test_client() -> (Arc<BridgeClient>, tokio::task::JoinHandle<Result<(), BridgeError>>) {
        let ((c2s_w, c2s_r), (s2c_w, s2c_r)) = (tokio::io::duplex(4096), tokio::io::duplex(4096));
        let (_tx, ev_rx) = mpsc::channel(4);
        let server = tokio::spawn(async move { serve(c2s_r, s2c_w, Arc::new(NoopHandler), ev_rx).await });
        let hello = HelloReq { protocol: PROTOCOL_VERSION, host_version: "0.0.0-test".into(), vault_key: None };
        let (client, _events) = BridgeClient::connect(s2c_r, c2s_w, hello).await.expect("connect");
        (Arc::new(client), server)
    }

    async fn make_forward(client: &Arc<BridgeClient>, id: &str, port: u16, wsl_port: u16) -> ActiveForward {
        let kind = StreamKind::PortForward { profile_id: id.into(), guest_port: port };
        let handle = start_loopback_forward(Arc::clone(client), kind).await.expect("bind loopback forward");
        ActiveForward { handle, wsl_port }
    }

    #[test]
    fn close_forwards_scopes_epochs_per_key_and_profile() {
        let state = WinAppState::default();
        let (k_a, k_b) = (("p1".to_owned(), 8080), ("p2".to_owned(), 8080));
        let (snap_a, snap_b) = {
            let reg = state.forwards.lock().unwrap_or_else(PoisonError::into_inner);
            (reg.snapshot_epochs(&k_a), reg.snapshot_epochs(&k_b))
        };
        state.close_forwards_for("p2");
        {
            let reg = state.forwards.lock().unwrap_or_else(PoisonError::into_inner);
            assert!(!reg.is_close_stale(&k_a, snap_a) && reg.is_close_stale(&k_b, snap_b));
        }
        state.close_all_forwards();
        assert!(state.forwards.lock().unwrap_or_else(PoisonError::into_inner).is_close_stale(&k_a, snap_a));
    }

    #[tokio::test]
    async fn commit_forward_reuses_reopened_port_without_rollback_and_isolates_profiles() {
        let (client, server) = test_client().await;
        let mut reg = ForwardRegistry::default();
        let (k_p1, k_p1_other) = (("p1".to_owned(), 8080), ("p1".to_owned(), 8081));

        // 1. Call A snapshots, port closes, Call B re-opens and inserts, Call A finishes -> Reused.
        let (snap_a, open_a) = reg.begin_open(&k_p1);
        assert!(reg.mark_closed(k_p1.clone()).is_none());
        let (snap_b, open_b) = reg.begin_open(&k_p1);
        let fb = make_forward(&client, "p1", 8080, 31000).await;
        let port_b = fb.handle.port();
        assert!(matches!(reg.commit_forward(k_p1.clone(), fb, snap_b, open_b, false), CommitForwardOutcome::Inserted(p) if p == port_b));
        let fa = make_forward(&client, "p1", 8080, 31000).await;
        assert!(matches!(reg.commit_forward(k_p1.clone(), fa, snap_a, open_a, false), CommitForwardOutcome::Reused { existing_port, .. } if existing_port == port_b));
        assert_eq!(reg.live_entry(&k_p1), Some((port_b, 31000)));

        // 2. Closed without re-open triggers ClosedWhileOpening; newer open supersedes rollback.
        let (snap_c, open_c) = reg.begin_open(&k_p1_other);
        assert!(reg.mark_closed(k_p1_other.clone()).is_none());
        let fc = make_forward(&client, "p1", 8081, 31001).await;
        assert!(reg.is_latest_open(&k_p1_other, open_c));
        assert!(matches!(reg.commit_forward(k_p1_other.clone(), fc, snap_c, open_c, false), CommitForwardOutcome::ClosedWhileOpening(_)));
        let (snap_a2, open_a2) = reg.begin_open(&k_p1_other);
        assert!(!reg.is_latest_open(&k_p1_other, open_c) && reg.is_latest_open(&k_p1_other, open_a2));

        // 3. Unrelated profile B close does not block profile A; 4. stale daemon returns DaemonStale.
        assert!(reg.mark_closed(("p2".into(), 8081)).is_none() && reg.mark_profile_closed("p2").is_empty());
        let fa2 = make_forward(&client, "p1", 8081, 31001).await;
        let port_a2 = fa2.handle.port();
        assert!(matches!(reg.commit_forward(k_p1_other, fa2, snap_a2, open_a2, false), CommitForwardOutcome::Inserted(p) if p == port_a2));
        let fd = make_forward(&client, "p1", 8080, 31000).await;
        assert!(matches!(reg.commit_forward(k_p1, fd, snap_b, open_b, true), CommitForwardOutcome::DaemonStale(_)));

        close_handles(reg.clear_all());
        server.abort();
    }

    #[tokio::test]
    async fn reconcile_profile_ports_and_live_entry_wsl_port_checks() {
        let (client, server) = test_client().await;
        let mut reg = ForwardRegistry::default();
        let (k1, k2, k_other) = (("p1".to_owned(), 3000), ("p1".to_owned(), 8000), ("p2".to_owned(), 3000));
        let ((s1, o1), (s2, o2), (so, oo)) = (reg.begin_open(&k1), reg.begin_open(&k2), reg.begin_open(&k_other));
        let f1 = make_forward(&client, "p1", 3000, 41000).await;
        let f2 = make_forward(&client, "p1", 8000, 41001).await;
        let fo = make_forward(&client, "p2", 3000, 42000).await;
        let (p1, p_other) = (f1.handle.port(), fo.handle.port());
        assert!(matches!(reg.commit_forward(k1.clone(), f1, s1, o1, false), CommitForwardOutcome::Inserted(_)));
        assert!(matches!(reg.commit_forward(k2.clone(), f2, s2, o2, false), CommitForwardOutcome::Inserted(_)));
        assert!(matches!(reg.commit_forward(k_other.clone(), fo, so, oo, false), CommitForwardOutcome::Inserted(_)));
        assert_eq!(reg.live_entry(&k1), Some((p1, 41000)));
        assert_ne!(reg.live_entry(&k1).map(|(_, w)| w), Some(49999));

        // Changed wsl_port on latest non-stale open replaces stale entry cleanly.
        let (s1_new, o1_new) = reg.begin_open(&k1);
        let f1_new = make_forward(&client, "p1", 3000, 41999).await;
        let p1_new = f1_new.handle.port();
        let outcome = reg.commit_forward(k1.clone(), f1_new, s1_new, o1_new, false);
        assert!(matches!(outcome, CommitForwardOutcome::Replaced { local_port, .. } if local_port == p1_new));
        if let CommitForwardOutcome::Replaced { stale, .. } = outcome { stale.close(); }
        assert_eq!(reg.live_entry(&k1), Some((p1_new, 41999)));

        // Reconcile closes removed/null port 8000 while keeping live 3000 and profile p2.
        let closed = reg.reconcile_profile_ports("p1", &HashSet::from([3000]));
        assert_eq!(closed.len(), 1);
        close_handles(closed);
        assert!(reg.live_entry(&k2).is_none() && reg.live_entry(&k1) == Some((p1_new, 41999)));
        let closed_p1 = reg.reconcile_profile_ports("p1", &HashSet::new());
        assert_eq!(closed_p1.len(), 1);
        close_handles(closed_p1);
        assert!(reg.live_entry(&k1).is_none() && reg.live_entry(&k_other) == Some((p_other, 42000)));
        close_handles(reg.clear_all());
        server.abort();
    }
}
