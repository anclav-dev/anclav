//! Status mapping, unsynced-state scanning, and `RemoteMachines` wiring helpers
//! for host-side server project sync (ADR 0019, Phase 7b).

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anclav_app::{MachinePhase, ProjectPlan, ProjectSync, RuntimeStatus};
use anclav_domain::{Fault, Profile, ProfileId, SyncRefusal, SyncReport, ToReview};
use anclav_sync::retry::Refused;
use anclav_sync::{Status, Stop};
use anclav_vmm_client::spec;
use anclav_vmm_protocol::ProjectSpec;
use anclav_vmm_protocol::lock::FileLock;

use super::spawn::StopEntry;
use super::{RemoteSync, State};
use crate::machines::{RemoteMachines, short_dir_name};

/// Projects whose last sync before the machine stopped did not finish.
pub(crate) fn unsynced(state_dir: &Path) -> Vec<String> {
    let Ok(files) = std::fs::read_dir(state_dir) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for f in files.flatten() {
        let file = f.file_name().to_string_lossy().into_owned();
        let Some(name) = file.strip_prefix("sync-").and_then(|n| n.strip_suffix(".json")) else {
            continue;
        };
        let state: Option<serde_json::Value> = std::fs::read(f.path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        if state.is_some_and(|s| s["last_sync_complete"] == serde_json::Value::Bool(false)) {
            names.push(name.to_owned());
        }
    }
    names.sort();
    names
}

pub(crate) fn reported(name: &str, s: &Status) -> (ProjectSync, SyncReport) {
    let full = SyncReport {
        pending: s.pending,
        files: s.files,
        conflicts: s.conflicts.clone(),
        conflict_count: s.conflicts.len(),
        held_back: s.held.clone(),
        held_back_count: s.held.len(),
        guest_kept: s.guest_kept.clone(),
        guest_kept_count: s.guest_kept.len(),
        not_synced: s.skipped,
        external_links: s.external_links,
        put_back: s.put_back,
        review_count: s.review.len(),
        to_review: s
            .review
            .iter()
            .map(|r| ToReview {
                path: r.path.clone(),
                hash: r.hash.to_string(),
            })
            .collect(),
        mac_hooks: s.mac_hooks.clone(),
        error: s.error.as_ref().map(ToString::to_string),
        fault: s.error.as_ref().map(fault),
    };
    let capped = ProjectSync {
        name: name.to_owned(),
        state: s.to_string(),
        report: Some(full.capped()),
    };
    (capped, full)
}

fn fault(stop: &Stop) -> Fault {
    match stop {
        Stop::TooLarge { limit_gib } => Fault::TooLarge {
            limit_gib: *limit_gib,
        },
        Stop::DiskNearlyFull => Fault::DiskNearlyFull,
        Stop::BothChanged { path } => Fault::BothChanged { path: path.clone() },
        Stop::Unreachable(_) => Fault::SyncUnreachable,
        Stop::Broke(_) => Fault::SyncBroke,
        Stop::FolderGone => Fault::ProjectFolderGone,
        Stop::FolderReplaced => Fault::ProjectFolderReplaced,
        Stop::ObjectsWaiting(o) => Fault::GitObjectsWaiting {
            path: o.path.clone(),
            on_machine: o.on_guest,
        },
        Stop::MassDeletion(m) => Fault::MassDeletion {
            files: u64::try_from(m.files).unwrap_or(u64::MAX),
            on_machine: m.on_guest,
        },
        Stop::Refused(t) => Fault::SyncRefused {
            path: t.path.clone(),
            why: match t.kind {
                Refused::DiskFull => SyncRefusal::DiskFull,
                Refused::NameTooLong => SyncRefusal::NameTooLong,
                Refused::NotWritable => SyncRefusal::NotWritable,
                Refused::RecoveryFull => SyncRefusal::RecoveryFull,
                Refused::TooLargeToKeep => SyncRefusal::TooLargeToKeep,
                Refused::Other => SyncRefusal::Other,
            },
            on_machine: t.on_guest,
        },
    }
}

pub(crate) fn failed(name: &str, fault: Fault, detail: &str) -> (ProjectSync, SyncReport) {
    let (_, mut full) = reported(name, &Status::default());
    full.error = Some(detail.to_owned());
    full.fault = Some(fault);
    let capped = ProjectSync {
        name: name.to_owned(),
        state: format!("error: {detail}"),
        report: Some(full.capped()),
    };
    (capped, full)
}

pub(crate) fn starting(name: &str) -> ProjectSync {
    ProjectSync {
        name: name.to_owned(),
        state: "starting".into(),
        report: None,
    }
}

pub(super) fn prune_removed(
    state: &mut State,
    id: &ProfileId,
    specs: &[ProjectSpec],
    to_stop: &mut Vec<StopEntry>,
) -> bool {
    let mut changed = false;
    if let Some(running) = state.running.get_mut(id) {
        let mut kept = HashMap::with_capacity(running.len());
        let mut removed = Vec::new();
        for (name, entry) in std::mem::take(running) {
            if specs.contains(&entry.spec) {
                kept.insert(name, entry);
            } else {
                removed.push(name.clone());
                to_stop.push((name, entry.wake, entry.done));
            }
        }
        *running = kept;
        if running.is_empty() {
            state.running.remove(id);
        }
        for name in removed {
            changed |= update_status(state, id, &name, None, None);
        }
    }
    if let Some(statuses) = state.statuses.get(id) {
        let dropped: Vec<String> = statuses
            .keys()
            .filter(|name| !specs.iter().any(|s| s.name == **name))
            .cloned()
            .collect();
        for name in dropped {
            changed |= update_status(state, id, &name, None, None);
        }
    }
    changed
}

pub(super) fn running_matches(state: &State, id: &ProfileId, specs: &[ProjectSpec]) -> bool {
    let running = state.running.get(id);
    let statuses = state.statuses.get(id);
    if specs.is_empty() {
        return running.is_none_or(HashMap::is_empty) && statuses.is_none_or(BTreeMap::is_empty);
    }
    let Some(running) = running else {
        return false;
    };
    running.len() == specs.len()
        && statuses.is_some_and(|s| s.len() == specs.len())
        && specs
            .iter()
            .all(|spec| running.get(&spec.name).is_some_and(|r| r.spec == *spec))
}

pub(super) fn update_status(
    state: &mut State,
    id: &ProfileId,
    name: &str,
    capped: Option<ProjectSync>,
    full: Option<SyncReport>,
) -> bool {
    let key = (id.clone(), name.to_owned());
    match full {
        Some(report) => {
            state.reports.insert(key, report);
        }
        None => {
            state.reports.remove(&key);
        }
    }
    if let Some(next) = capped {
        let map = state.statuses.entry(id.clone()).or_default();
        if map.get(name) == Some(&next) {
            return false;
        }
        map.insert(name.to_owned(), next);
        true
    } else {
        let Some(map) = state.statuses.get_mut(id) else {
            return false;
        };
        let removed = map.remove(name).is_some();
        if map.is_empty() {
            state.statuses.remove(id);
        }
        removed
    }
}

pub(super) fn release_unused_lock(state: &mut State, id: &ProfileId) -> Option<FileLock> {
    state
        .running
        .get(id)
        .is_none_or(HashMap::is_empty)
        .then(|| state.locks.remove(id))
        .flatten()
}

pub(crate) fn remove_if_exists(dir: &Path) -> crate::machines::Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

impl<P, S, K> RemoteMachines<P, S, K> {
    /// Sets persistent sync state root without enabling background sync supervision
    /// (for short-lived CLI processes so they never compete with the desktop app):
    /// nor do they take over serving a Direct VPS profile's API keys.
    #[must_use]
    pub fn with_state_root(mut self, state_root: PathBuf) -> Self {
        self.state_root = state_root;
        self.sync = Arc::new(RemoteSync::inactive());
        self.serves_vault = false;
        self
    }

    /// Enables host-side project sync supervision with persistent state storage
    /// and host privacy markers (for long-lived processes like the desktop app).
    #[must_use]
    pub fn with_sync_supervisor(mut self, state_root: PathBuf, host_markers: Vec<String>) -> Self {
        self.state_root = state_root;
        self.sync = Arc::new(RemoteSync::new(host_markers));
        self
    }

    /// Registers an observer invoked when a server profile's project sync status changes.
    pub fn set_sync_observer(&self, observer: impl Fn(&ProfileId) + Send + Sync + 'static) {
        self.sync.set_observer(Arc::new(observer));
    }

    /// Stops all host-side project sync threads (called on application exit).
    pub fn stop_all_sync(&self) {
        self.sync.stop_everything();
    }

    /// Persistent folder for profile `id`'s sync state and host-build records.
    pub fn state_dir(&self, id: &ProfileId) -> PathBuf {
        self.state_root.join(short_dir_name(id))
    }

    /// Overlays host-managed project sync statuses onto a running machine status.
    pub(crate) fn with_projects(&self, id: &ProfileId, mut status: RuntimeStatus) -> RuntimeStatus {
        if let RuntimeStatus::Running { projects, .. } = &mut status {
            *projects = self.sync.statuses(id);
        }
        status
    }

    /// Reconciles host-side project sync loops when the remote machine is `Ready`.
    pub(crate) fn reconcile_sync(&self, profile: &Profile, status: &RuntimeStatus) {
        let RuntimeStatus::Running {
            phase: MachinePhase::Ready,
            ..
        } = status
        else {
            return;
        };
        let plans = ProjectPlan::of(profile, &status.identity(profile).user);
        let specs = spec::projects(&plans);
        self.sync.reconcile(
            &profile.id,
            &self.dir(&profile.id),
            &self.state_dir(&profile.id),
            specs,
        );
    }
}
