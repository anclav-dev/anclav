//! Cached status and server `boot_id` state for [`RemoteMachines`]: fast-path
//! status reads over an already-forwarded `control.sock`, unreachable fallback,
//! and per-server boot tracking.

use std::sync::PoisonError;
use std::time::{SystemTime, UNIX_EPOCH};

use anclav_app::{
    AdapterError, MachineReach, ProfileStore, RuntimeStatus, SecretVault, ServerStore, ServerVault,
};
use anclav_domain::{ProfileId, ServerId};
use anclav_vmm_client::status;
use anclav_vmm_protocol::ControlRequest;

use crate::machines::{FORWARDED, RemoteMachines, Result};

/// What the app last knew of a machine on a server.
#[derive(Debug, Default, Clone)]
pub(crate) struct Known {
    /// Its last status while it was reached.
    pub(crate) last: Option<RuntimeStatus>,
    /// Since when its server has not been reached.
    pub(crate) unreached_since: Option<u64>,
}

fn now_s() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl<P, S, K> RemoteMachines<P, S, K> {
    /// Latest `boot_id` reported by `server`'s helper, if observed in this session.
    pub fn last_boot_id(&self, server: &ServerId) -> Option<String> {
        self.boot_ids
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(server)
            .cloned()
    }

    /// Snapshot of all `(ServerId, boot_id)` pairs observed from server helper reports.
    pub fn seen_boot_ids(&self) -> Vec<(ServerId, String)> {
        self.boot_ids
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }

    /// Drops any cached `boot_id` observed for `server` (called when a server is removed).
    pub fn forget_boot_id(&self, server: &ServerId) {
        self.boot_ids
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(server);
    }
}

impl<P: ProfileStore, S: ServerStore, K: ServerVault + SecretVault> RemoteMachines<P, S, K> {
    pub(crate) fn remember(&self, id: &ProfileId, status: &RuntimeStatus) {
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let k = known.entry(id.clone()).or_default();
        k.last = Some(status.clone());
        k.unreached_since = None;
    }

    /// Last known status without talking to the server (for non-blocking UI lists).
    pub(crate) fn cached_status(&self, id: &ProfileId) -> RuntimeStatus {
        let known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(k) = known.get(id) else {
            return status::stopped(None, String::new);
        };
        let Some(mut s) = k.last.clone() else {
            return status::stopped(None, String::new);
        };
        if let (Some(since), RuntimeStatus::Running { reach, .. }) = (k.unreached_since, &mut s) {
            *reach = MachineReach::Unreachable { since };
        }
        drop(known);
        self.with_projects(id, s)
    }

    /// What is shown while the server does not answer: the machine as last
    /// seen, marked unreachable (it runs on meanwhile), or the error itself
    /// when it was never seen running.
    pub(crate) fn unreached(&self, id: &ProfileId, e: AdapterError) -> Result<RuntimeStatus> {
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let k = known.entry(id.clone()).or_default();
        let since = *k.unreached_since.get_or_insert_with(now_s);
        let Some(mut last @ RuntimeStatus::Running { .. }) = k.last.clone() else {
            return Err(e);
        };
        drop(known);
        if let RuntimeStatus::Running { reach, .. } = &mut last {
            *reach = MachineReach::Unreachable { since };
        }
        Ok(self.with_projects(id, last))
    }

    /// Fast-path status read over an already-forwarded local `control.sock`:
    /// avoids spawning SSH or running `systemctl` on the server while all
    /// forwarded sockets are live. Returns `None` when any forwarded socket is
    /// absent or `control.sock` does not answer, falling back to [`Self::read`].
    pub(crate) fn fast_status(&self, id: &ProfileId) -> Option<RuntimeStatus> {
        let dir = self.dir(id);
        if !FORWARDED.iter().all(|s| dir.join(s).exists()) {
            return None;
        }
        let vm = anclav_vmm_client::control::request(&dir, &ControlRequest::Status)
            .ok()
            .flatten()?;
        let mut s = status::running(vm, &dir);
        if let RuntimeStatus::Running { reach, .. } = &mut s {
            *reach = MachineReach::Connected;
        }
        if let Ok(Some(profile)) = self.profiles.load(id) {
            self.reconcile_sync(&profile, &s);
        }
        let s = self.with_projects(id, s);
        self.remember(id, &s);
        Some(s)
    }
}
