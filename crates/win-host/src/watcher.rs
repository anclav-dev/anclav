//! Debounced Windows-side filesystem watcher for 9p-mounted project folders.
//!
//! - Uses a shared `Mutex<HashSet<ProjectKey>>` + `Notify` for pre-coalescing,
//!   so an edit burst in one project can never drop dirty notifications for
//!   another watched project.
//! - Treats `notify` error callbacks (including Windows `ReadDirectoryChangesW`
//!   buffer overflow / rescan errors) as dirty notifications rather than dropping them.
//! - Drops/unwatches `RecommendedWatcher` outside the `entries` lock.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anclav_win_bridge::ProjectDirty;
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use thiserror::Error;
use tokio::sync::{Notify, mpsc};
use tokio::task::JoinHandle;

const DEFAULT_DEBOUNCE: Duration = Duration::from_millis(150);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProjectKey {
    pub profile_id: String,
    pub project: String,
}

#[derive(Debug, Error)]
pub enum WatchError {
    #[error("filesystem watcher error: {0}")]
    Notify(#[from] notify::Error),
    #[error("watched directory does not exist: {0}")]
    MissingDir(PathBuf),
}

struct WatchedEntry {
    root: PathBuf,
    watcher: RecommendedWatcher,
}

/// Pre-RPC snapshot of per-profile and per-project unwatch epochs for a single profile.
#[derive(Debug, Clone)]
pub struct ProfileEpochSnapshot {
    profile_epoch: u64,
    key_epochs: HashMap<String, u64>,
}

impl ProfileEpochSnapshot {
    pub fn profile_epoch(&self) -> u64 { self.profile_epoch }
    pub fn key_epoch(&self, project: &str) -> u64 {
        self.key_epochs.get(project).copied().unwrap_or(0)
    }
}

#[derive(Default)]
struct WatcherEntries {
    active: HashMap<ProjectKey, WatchedEntry>,
    key_epochs: HashMap<ProjectKey, u64>,
    profile_epochs: HashMap<String, u64>,
}

/// Manages native host watchers for bound project folders and emits debounced
/// [`ProjectDirty`] notifications on a channel.
pub struct ProjectWatcher {
    entries: Mutex<WatcherEntries>,
    pending: Arc<Mutex<HashSet<ProjectKey>>>,
    wake: Arc<Notify>,
    debounce_task: JoinHandle<()>,
}

impl std::fmt::Debug for ProjectWatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let count = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .active
            .len();
        f.debug_struct("ProjectWatcher")
            .field("watched_projects", &count)
            .finish_non_exhaustive()
    }
}

impl Drop for ProjectWatcher {
    fn drop(&mut self) {
        self.debounce_task.abort();
    }
}

impl ProjectWatcher {
    /// Creates a new watcher with the default 150 ms debounce window.
    pub fn new(dirty_tx: mpsc::Sender<ProjectDirty>) -> Self {
        Self::with_debounce(dirty_tx, DEFAULT_DEBOUNCE)
    }

    /// Creates a new watcher with a custom debounce interval (useful in tests).
    pub fn with_debounce(dirty_tx: mpsc::Sender<ProjectDirty>, debounce: Duration) -> Self {
        let pending = Arc::new(Mutex::new(HashSet::new()));
        let wake = Arc::new(Notify::new());
        let debounce_task = tokio::spawn(run_debounce_loop(
            Arc::clone(&pending),
            Arc::clone(&wake),
            dirty_tx,
            debounce,
        ));
        Self {
            entries: Mutex::new(WatcherEntries::default()),
            pending,
            wake,
            debounce_task,
        }
    }

    /// Atomically snapshots `profile_id`'s unwatch epoch and all per-project unwatch
    /// epochs before an async RPC so concurrent `remove_project` / `delete_profile`
    /// calls cannot be bypassed by late `watch_if_epoch` commits.
    pub fn snapshot_profile_epochs(&self, profile_id: &str) -> ProfileEpochSnapshot {
        let guard = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let profile_epoch = guard.profile_epochs.get(profile_id).copied().unwrap_or(0);
        let key_epochs = guard
            .key_epochs
            .iter()
            .filter(|(k, _)| k.profile_id == profile_id)
            .map(|(k, &v)| (k.project.clone(), v))
            .collect();
        ProfileEpochSnapshot { profile_epoch, key_epochs }
    }

    /// Snapshots `(key_unwatch_epoch, profile_unwatch_epoch)` for `(profile_id, project)`.
    pub fn snapshot_epochs(&self, profile_id: &str, project: &str) -> (u64, u64) {
        let key = ProjectKey {
            profile_id: profile_id.to_owned(),
            project: project.to_owned(),
        };
        let guard = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        (
            guard.key_epochs.get(&key).copied().unwrap_or(0),
            guard.profile_epochs.get(profile_id).copied().unwrap_or(0),
        )
    }

    /// Starts (or replaces) a recursive watch for `(profile_id, project)` at `host_dir`.
    pub fn watch(
        &self,
        profile_id: impl Into<String>,
        project: impl Into<String>,
        host_dir: &Path,
    ) -> Result<(), WatchError> {
        let pid = profile_id.into();
        let proj = project.into();
        let (k_ep, p_ep) = self.snapshot_epochs(&pid, &proj);
        self.watch_if_epoch(pid, proj, host_dir, Some(k_ep), p_ep).map(|_| ())
    }

    /// Starts (or replaces) a recursive watch iff neither the per-project nor
    /// per-profile unwatch epoch advanced since the caller snapshotted them.
    /// Returns `Ok(false)` (dropping the new OS watcher outside the lock) if stale.
    pub fn watch_if_epoch(
        &self,
        profile_id: impl Into<String>,
        project: impl Into<String>,
        host_dir: &Path,
        expected_key_epoch: Option<u64>,
        expected_profile_epoch: u64,
    ) -> Result<bool, WatchError> {
        if !host_dir.is_dir() {
            return Err(WatchError::MissingDir(host_dir.to_path_buf()));
        }
        let key = ProjectKey {
            profile_id: profile_id.into(),
            project: project.into(),
        };
        let pending = Arc::clone(&self.pending);
        let wake = Arc::clone(&self.wake);
        let key_for_cb = Arc::new(key.clone());
        let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            let should_mark = match res {
                Ok(ev) => !ev.kind.is_access(),
                // Treat overflow/rescan errors as dirty so sync never misses edits.
                Err(_) => true,
            };
            if should_mark {
                let inserted = pending
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .insert((*key_for_cb).clone());
                if inserted {
                    wake.notify_one();
                }
            }
        })?;
        watcher.watch(host_dir, RecursiveMode::Recursive)?;

        let commit = {
            let mut guard = self
                .entries
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let prof_stale = guard.profile_epochs.get(&key.profile_id).copied().unwrap_or(0)
                != expected_profile_epoch;
            let key_stale = expected_key_epoch.is_some_and(|exp| {
                guard.key_epochs.get(&key).copied().unwrap_or(0) != exp
            });
            if prof_stale || key_stale {
                Err((watcher, key))
            } else {
                Ok(guard.active.insert(
                    key,
                    WatchedEntry {
                        root: host_dir.to_path_buf(),
                        watcher,
                    },
                ))
            }
        };
        match commit {
            Ok(old) => {
                // Drop/unwatch previous watcher outside the mutex.
                if let Some(mut prev) = old {
                    let _ = prev.watcher.unwatch(&prev.root);
                }
                Ok(true)
            }
            Err((mut stale_watcher, key)) => {
                let _ = stale_watcher.unwatch(host_dir);
                drop(stale_watcher);
                let entries = self.entries.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                if !entries.active.contains_key(&key) {
                    self.pending.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&key);
                }
                Ok(false)
            }
        }
    }

    /// Stops watching a single project binding and purges any pending dirty entry.
    pub fn unwatch(&self, profile_id: &str, project: &str) -> bool {
        let key = ProjectKey {
            profile_id: profile_id.to_owned(),
            project: project.to_owned(),
        };
        let removed = {
            let mut guard = self
                .entries
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let ep = guard.key_epochs.entry(key.clone()).or_insert(0);
            *ep = ep.wrapping_add(1);
            guard.active.remove(&key)
        };
        let existed = if let Some(mut entry) = removed {
            let _ = entry.watcher.unwatch(&entry.root);
            drop(entry);
            true
        } else {
            false
        };
        let entries = self.entries.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if !entries.active.contains_key(&key) {
            self.pending.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&key);
        }
        existed
    }

    /// Stops all project watchers belonging to `profile_id` and purges pending entries.
    pub fn unwatch_profile(&self, profile_id: &str) {
        let removed: Vec<WatchedEntry> = {
            let mut guard = self
                .entries
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let ep = guard.profile_epochs.entry(profile_id.to_owned()).or_insert(0);
            *ep = ep.wrapping_add(1);
            let keys: Vec<ProjectKey> = guard
                .active
                .keys()
                .filter(|k| k.profile_id == profile_id)
                .cloned()
                .collect();
            keys.into_iter().filter_map(|k| guard.active.remove(&k)).collect()
        };
        for mut entry in removed {
            let _ = entry.watcher.unwatch(&entry.root);
        }
        let entries = self.entries.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        self.pending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|k| k.profile_id != profile_id || entries.active.contains_key(k));
    }

    /// Number of currently watched projects.
    pub fn watched_count(&self) -> usize {
        self.entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .active
            .len()
    }
}

async fn run_debounce_loop(
    pending: Arc<Mutex<HashSet<ProjectKey>>>,
    wake: Arc<Notify>,
    dirty_tx: mpsc::Sender<ProjectDirty>,
    debounce: Duration,
) {
    loop {
        wake.notified().await;
        tokio::time::sleep(debounce).await;
        let batch: Vec<ProjectKey> = pending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .drain()
            .collect();
        for key in batch {
            if dirty_tx
                .send(ProjectDirty {
                    profile_id: key.profile_id,
                    project: key.project,
                })
                .await
                .is_err()
            {
                return;
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn unwatch_and_unwatch_profile_purge_pending_dirty_entries() {
        let (tx, mut rx) = mpsc::channel(8);
        let watcher = ProjectWatcher::with_debounce(tx, Duration::from_millis(80));
        {
            let mut p = watcher
                .pending
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            p.insert(ProjectKey { profile_id: "p1".into(), project: "a".into() });
            p.insert(ProjectKey { profile_id: "p2".into(), project: "b".into() });
            p.insert(ProjectKey { profile_id: "p2".into(), project: "c".into() });
            p.insert(ProjectKey { profile_id: "keep".into(), project: "k".into() });
        }
        watcher.wake.notify_one();
        watcher.unwatch("p1", "a");
        watcher.unwatch_profile("p2");

        let only = tokio::time::timeout(Duration::from_secs(1), rx.recv())
            .await
            .expect("debounce fired")
            .expect("dirty item");
        assert_eq!(only.profile_id, "keep");
        assert_eq!(only.project, "k");
        assert!(
            tokio::time::timeout(Duration::from_millis(120), rx.recv())
                .await
                .is_err(),
            "unwatched entries must not fire"
        );
    }

    #[tokio::test]
    async fn watch_if_epoch_rejects_stale_key_or_profile_unwatch() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (tx, _rx) = mpsc::channel(8);
        let watcher = ProjectWatcher::with_debounce(tx, Duration::from_millis(50));
        let (k_ep, p_ep) = watcher.snapshot_epochs("p1", "repo");
        watcher.unwatch("p1", "repo");
        let key = ProjectKey { profile_id: "p1".into(), project: "repo".into() };
        watcher.pending.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(key.clone());
        assert!(!watcher.watch_if_epoch("p1", "repo", dir.path(), Some(k_ep), p_ep).expect("stale key"));
        assert_eq!(watcher.watched_count(), 0);
        assert!(!watcher.pending.lock().unwrap_or_else(std::sync::PoisonError::into_inner).contains(&key));

        let (k2, p2) = watcher.snapshot_epochs("p1", "repo");
        watcher.unwatch_profile("p1");
        assert!(!watcher.watch_if_epoch("p1", "repo", dir.path(), Some(k2), p2).expect("stale profile"));
        assert_eq!(watcher.watched_count(), 0);

        let (k3, p3) = watcher.snapshot_epochs("p1", "repo");
        assert!(watcher.watch_if_epoch("p1", "repo", dir.path(), Some(k3), p3).expect("fresh watch"));
        assert_eq!(watcher.watched_count(), 1);
    }
}
