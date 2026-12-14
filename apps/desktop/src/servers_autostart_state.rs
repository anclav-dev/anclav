//! In-memory deduplication and pending manual-restart state for server reboot
//! handling (`servers_autostart.rs`).

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, PoisonError};

use anclav_domain::{ProfileId, ServerId};
use serde::Serialize;

/// One server that rebooted with `auto_start == false` while machines were running on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerRestartView {
    pub server_id: String,
    pub server_name: String,
    pub profile_ids: Vec<String>,
}

/// Per-server in-flight guard, session dedup table, and pending manual-restart
/// notices for reboot handling.
#[derive(Debug, Default)]
pub struct ServerAutoStarts {
    state: Mutex<AutoStartState>,
}

#[derive(Debug, Default)]
struct AutoStartState {
    /// Currently running worker's `boot_id` per server.
    in_flight: HashMap<ServerId, String>,
    handled_boot: HashMap<ServerId, String>,
    /// Latest different `boot_id` observed while a worker was in flight.
    pending_boot: HashMap<ServerId, String>,
    /// Servers that rebooted with `auto_start == false` awaiting user action.
    pending_manual: HashMap<ServerId, Vec<ProfileId>>,
    /// Servers currently executing a user-triggered manual restart.
    starting_manual: HashSet<ServerId>,
}

fn lock(m: &Mutex<AutoStartState>) -> MutexGuard<'_, AutoStartState> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl ServerAutoStarts {
    /// Claims handling for `(server, boot_id)`; returns `false` if this server
    /// already has an auto-start worker in flight (queuing a different `boot_id`
    /// for the active worker) or already handled `boot_id`.
    pub(crate) fn try_start(&self, server: &ServerId, boot_id: &str) -> bool {
        let mut state = lock(&self.state);
        if let Some(active) = state.in_flight.get(server) {
            if active != boot_id {
                state.pending_boot.insert(server.clone(), boot_id.to_owned());
            }
            return false;
        }
        if state.handled_boot.get(server).map(String::as_str) == Some(boot_id) {
            return false;
        }
        state.pending_boot.remove(server);
        state.in_flight.insert(server.clone(), boot_id.to_owned());
        true
    }

    /// Records the outcome of one boot iteration and returns a queued `boot_id`
    /// if a newer boot arrived while this server was in flight (keeping
    /// `in_flight` held); otherwise releases `in_flight`.
    pub(crate) fn complete_step(&self, server: &ServerId, handled_boot_id: Option<String>) -> Option<String> {
        let mut state = lock(&self.state);
        if let Some(boot_id) = &handled_boot_id {
            state.handled_boot.insert(server.clone(), boot_id.clone());
        }
        if let Some(pending) = state.pending_boot.remove(server)
            && handled_boot_id.as_deref() != Some(pending.as_str())
            && state.handled_boot.get(server).map(String::as_str) != Some(pending.as_str())
        {
            state.in_flight.insert(server.clone(), pending.clone());
            return Some(pending);
        }
        state.in_flight.remove(server);
        None
    }

    /// Releases `in_flight` and drops any queued boot on spawn failure or abort.
    pub(crate) fn abort(&self, server: &ServerId) {
        let mut state = lock(&self.state);
        state.in_flight.remove(server);
        state.pending_boot.remove(server);
    }

    /// Records pending manual-restart profiles for `server`; returns `true` if
    /// the pending manual-restart map changed.
    pub(crate) fn set_manual(&self, server: &ServerId, wanted: Vec<ProfileId>) -> bool {
        let mut deduped = Vec::with_capacity(wanted.len());
        let mut seen = HashSet::with_capacity(wanted.len());
        for pid in wanted {
            if seen.insert(pid.clone()) {
                deduped.push(pid);
            }
        }
        let mut state = lock(&self.state);
        if deduped.is_empty() {
            return state.pending_manual.remove(server).is_some();
        }
        if state.pending_manual.get(server) == Some(&deduped) {
            return false;
        }
        state.pending_manual.insert(server.clone(), deduped);
        true
    }

    /// Claims an in-flight manual start for `server`, cloning its pending
    /// profiles while keeping `pending_manual` intact. Returns `None` if a
    /// manual start is already running for `server` or nothing is pending.
    pub(crate) fn begin_manual_start(&self, server: &ServerId) -> Option<Vec<ProfileId>> {
        let mut state = lock(&self.state);
        if state.starting_manual.contains(server) {
            return None;
        }
        let wanted = state.pending_manual.get(server)?.clone();
        if wanted.is_empty() {
            return None;
        }
        state.starting_manual.insert(server.clone());
        Some(wanted)
    }

    /// Releases the in-flight manual-start mark for `server` and prunes only
    /// `resolved` profiles from `pending_manual`, preserving any concurrent
    /// dismiss or forget.
    pub(crate) fn finish_manual_start(&self, server: &ServerId, resolved: &[ProfileId]) {
        let mut state = lock(&self.state);
        state.starting_manual.remove(server);
        if resolved.is_empty() {
            return;
        }
        let resolved_set: HashSet<&ProfileId> = resolved.iter().collect();
        if let Some(profiles) = state.pending_manual.get_mut(server) {
            profiles.retain(|pid| !resolved_set.contains(pid));
            if profiles.is_empty() {
                state.pending_manual.remove(server);
            }
        }
    }

    /// Releases only the in-flight manual-start mark on panic or early abort,
    /// leaving `pending_manual` untouched.
    pub(crate) fn abort_manual_start(&self, server: &ServerId) {
        lock(&self.state).starting_manual.remove(server);
    }

    /// Dismisses a pending manual-restart notice for `server`; returns `true` if
    /// one was present.
    pub(crate) fn dismiss_manual(&self, server: &ServerId) -> bool {
        lock(&self.state).pending_manual.remove(server).is_some()
    }

    /// Removes `profile` from any pending manual-restart notice, dropping any
    /// server whose list becomes empty; returns `true` if anything changed.
    pub(crate) fn prune_profile(&self, profile: &ProfileId) -> bool {
        let mut state = lock(&self.state);
        let mut changed = false;
        state.pending_manual.retain(|_, profiles| {
            let before = profiles.len();
            profiles.retain(|pid| pid != profile);
            if profiles.len() != before {
                changed = true;
            }
            !profiles.is_empty()
        });
        changed
    }

    /// Returns a snapshot of all pending manual-restart notices.
    pub(crate) fn pending_manual_snapshot(&self) -> Vec<(ServerId, Vec<ProfileId>)> {
        lock(&self.state)
            .pending_manual
            .iter()
            .map(|(sid, pids)| (sid.clone(), pids.clone()))
            .collect()
    }

    /// Drops all in-memory state for `server`; returns `true` if a pending
    /// manual-restart notice was removed.
    pub(crate) fn forget(&self, server: &ServerId) -> bool {
        let mut state = lock(&self.state);
        state.handled_boot.remove(server);
        state.pending_boot.remove(server);
        state.pending_manual.remove(server).is_some()
    }
}

/// Maps pending manual-restart entries into deterministically sorted UI views,
/// omitting servers that no longer exist in `names`.
pub(super) fn build_restart_views(
    pending: Vec<(ServerId, Vec<ProfileId>)>,
    names: &HashMap<ServerId, String>,
) -> Vec<ServerRestartView> {
    let mut views: Vec<ServerRestartView> = pending
        .into_iter()
        .filter_map(|(sid, pids)| {
            if pids.is_empty() {
                return None;
            }
            let server_name = names.get(&sid)?.clone();
            Some(ServerRestartView {
                server_id: sid.to_string(),
                server_name,
                profile_ids: pids.into_iter().map(|p| p.to_string()).collect(),
            })
        })
        .collect();
    views.sort_by(|a, b| {
        a.server_name
            .cmp(&b.server_name)
            .then_with(|| a.server_id.cmp(&b.server_id))
    });
    views
}

#[cfg(test)]
#[path = "servers_autostart_tests.rs"]
mod tests;
