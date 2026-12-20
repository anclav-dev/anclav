//! Keeping the page current with the data directory for the life of the app:
//! profiles made, changed or removed, machines started or stopped (from the
//! command line too), projects' sync, connection logs. Changes come from the
//! kernel ([`crate::watch`]) and name the profile they touched: only that
//! profile is read again, from its files. Old connection logs are dropped
//! hourly.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use serde::Serialize;
use tauri::Manager;
use crate::AppHandle;

use crate::Shared;
use crate::computer_tools_asks::ToolSyncTracker;
use crate::profile_rows::Scope;
#[cfg(target_os = "macos")]
use crate::{
    throttle::Throttle,
    watch::Watch,
    watched::{Changes, Targets},
};

/// A profile's connection logs changed; carries [`ConnectionsChanged`].
pub const CONNECTIONS_EVENT: &str = "connections";
const PRUNE_EVERY: Duration = Duration::from_secs(60 * 60);
/// Server machines' periodic status check ([`crate::server_poll`]).
const SERVER_POLL_EVERY: Duration = crate::server_poll::TICK_EVERY;
/// Only without kqueue: often enough that a machine started from a terminal
/// shows within a breath.
const POLL_EVERY: Duration = Duration::from_millis(1500);
/// The page reads a machine's connections again at most this often, however
/// busy the machine is.
#[cfg(target_os = "macos")]
const CONNECTIONS_EVERY: Duration = Duration::from_secs(1);
/// A machine's row is read again at most this often: what runs in a machine
/// can change its state in a loop (a page opened again and again), and must
/// not keep the page re-reading the list. Its first change shows at once.
#[cfg(target_os = "macos")]
const MACHINES_EVERY: Duration = Duration::from_millis(250);
/// Places watched from now on may have changed before their watch began: they
/// are listed again, a few times at most (each round watches only what is new).
#[cfg(target_os = "macos")]
const SETTLE_ROUNDS: usize = 4;

#[derive(Debug, Clone, Serialize)]
pub struct ConnectionsChanged {
    pub id: String,
}

#[cfg(target_os = "macos")]
/// The data directory's own folders: `profiles/` and `run/` (their entries
/// change when a profile or a run directory is made or removed), and the data
/// directory itself until both exist.
fn base_targets(core: &crate::core::Core) -> Targets {
    let layout = &core.layout;
    let mut t = Targets::default();
    let (profiles, runs, pending) = (layout.profiles(), layout.runs(), layout.pending_transfers());
    if !profiles.is_dir() || !runs.is_dir() || !pending.is_dir() {
        t.folders.push((layout.home().to_owned(), None));
    }
    t.folders.push((profiles, None));
    t.folders.push((runs, None));
    t.folders.push((pending, None));
    t
}

#[cfg(target_os = "macos")]
/// Where a profile's changes show: its folder (its files are replaced on a
/// change) and what the runtime names for its machine. `None` when it is gone.
fn profile_targets(core: &crate::core::Core, id: &str) -> Option<Targets> {
    let pid = anclav_domain::ProfileId::try_from(id).ok()?;
    let folder = core.layout.profile(&pid);
    if !folder.is_dir() {
        return None;
    }
    let m = core.runtime.local().watch_points(&pid);
    Some(Targets {
        folders: vec![(folder, Some(id.to_owned())), (m.dir, Some(id.to_owned()))],
        logs: m.logs.into_iter().map(|l| (l, id.to_owned())).collect(),
        processes: m.process.map(|p| (p, id.to_owned())).into_iter().collect(),
    })
}

fn profile_ids(core: &crate::core::Core) -> Vec<String> {
    std::fs::read_dir(core.layout.profiles())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str().map(str::to_owned))
        .filter(|name| anclav_domain::ProfileId::try_from(name.as_str()).is_ok())
        .collect()
}

/// Follows the data directory on a thread of its own.
pub fn start(app: AppHandle) {
    let spawned = std::thread::Builder::new().name("follow".into()).spawn(move || {
        #[cfg(target_os = "macos")]
        {
            if let Err(e) = crate::watch::raise_file_limit() {
                eprintln!("anclav: the open-files limit stays as it was ({e})");
            }
            match Watch::new() {
                Ok(watch) => return Follower::new(watch).run(&app),
                Err(e) => eprintln!("anclav: no kqueue ({e}); machines are checked every {POLL_EVERY:?}"),
            }
        }
        poll(&app);
    });
    if let Err(e) = spawned {
        eprintln!("anclav: nothing follows the machines: {e}");
    }
}

#[cfg(target_os = "macos")]
struct Follower {
    watch: Watch,
    /// What each profile has watched.
    profiles: BTreeMap<String, Targets>,
    connections: Throttle,
    machines: Throttle,
}

#[cfg(target_os = "macos")]
impl Follower {
    fn new(watch: Watch) -> Self {
        Self {
            watch,
            profiles: BTreeMap::new(),
            connections: Throttle::new(CONNECTIONS_EVERY),
            machines: Throttle::new(MACHINES_EVERY),
        }
    }

    fn run(mut self, app: &AppHandle) {
        let shared = app.state::<Shared>();
        let core = &shared.core;
        let mut pruned = Instant::now();
        let mut server_polled = Instant::now();
        let mut tool_sync = ToolSyncTracker::default();
        let mut changes = Changes::everything();
        loop {
            if !changes.is_empty() {
                changes = self.rewatch(core, changes);
            }
            let now = Instant::now();
            let mut moved: Vec<String> = changes
                .machines
                .iter()
                .filter(|id| self.machines.note(id, now))
                .cloned()
                .collect();
            moved.extend(self.machines.due(now));
            if changes.listing {
                shared.machines.publish(app, core, &Scope::All);
                shared.pending_transfers.sync_from_disk(app, core, true);
                tool_sync.sync(app, &shared, None);
            } else if !moved.is_empty() {
                let moved_for_tools = moved.clone();
                shared.machines.publish(app, core, &Scope::Only(moved));
                tool_sync.sync(app, &shared, Some(&moved_for_tools));
            }
            let mut told: Vec<String> = changes
                .connections
                .iter()
                .filter(|id| self.connections.note(id, now))
                .cloned()
                .collect();
            told.extend(self.connections.due(now));
            for id in told {
                let _ = tauri::Emitter::emit_to(
                    app,
                    crate::window::MAIN,
                    CONNECTIONS_EVENT,
                    ConnectionsChanged { id },
                );
            }
            let prune_in = PRUNE_EVERY.saturating_sub(pruned.elapsed());
            let server_in = SERVER_POLL_EVERY.saturating_sub(server_polled.elapsed());
            let wait = [self.connections.next(), self.machines.next()]
                .into_iter()
                .flatten()
                .fold(prune_in.min(server_in), |wait, at| {
                    at.saturating_duration_since(Instant::now()).min(wait)
                });
            changes = self.watch.wait(Some(wait));
            if server_polled.elapsed() >= SERVER_POLL_EVERY {
                crate::server_poll::tick(app, &shared);
                server_polled = Instant::now();
            }
            if pruned.elapsed() >= PRUNE_EVERY {
                crate::settings::prune_logs(core);
                pruned = Instant::now();
            }
        }
    }

    /// Watches what the changed profiles name now (every profile after a
    /// listing). Returns the changes with what the new watches found.
    fn rewatch(&mut self, core: &crate::core::Core, mut changes: Changes) -> Changes {
        let mut round = changes.clone();
        for _ in 0..SETTLE_ROUNDS {
            if round.listing {
                let ids = profile_ids(core);
                // Removed profiles are read again: their rows leave the list.
                changes
                    .machines
                    .extend(self.profiles.keys().filter(|id| !ids.contains(id)).cloned());
                self.profiles = ids
                    .into_iter()
                    .filter_map(|id| Some((id.clone(), profile_targets(core, &id)?)))
                    .collect();
            } else {
                for id in &round.machines {
                    match profile_targets(core, id) {
                        Some(t) => self.profiles.insert(id.clone(), t),
                        None => self.profiles.remove(id),
                    };
                }
            }
            let mut all = base_targets(core);
            for t in self.profiles.values() {
                all.extend(t);
            }
            let found = match self.watch.set(&all) {
                Ok(found) => found,
                Err(e) => {
                    // The watch looks at everything again shortly.
                    eprintln!("anclav: watching the machines failed ({e}); trying again");
                    return changes;
                }
            };
            round = Changes {
                listing: found.listing && !changes.listing,
                machines: found.machines.difference(&changes.machines).cloned().collect(),
                connections: std::collections::HashSet::new(),
            };
            changes.merge(found);
            if round.is_empty() {
                break;
            }
        }
        changes
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LogStamp {
    path: PathBuf,
    len: u64,
    modified: Option<SystemTime>,
}

fn snapshot_connection_logs(core: &crate::core::Core) -> BTreeMap<String, Vec<LogStamp>> {
    let mut out = BTreeMap::new();
    for id in profile_ids(core) {
        let Ok(pid) = anclav_domain::ProfileId::try_from(id.as_str()) else {
            continue;
        };
        let mut stamps: Vec<LogStamp> = core
            .runtime
            .local()
            .watch_points(&pid)
            .logs
            .into_iter()
            .filter_map(|path| {
                let meta = std::fs::metadata(&path).ok()?;
                Some(LogStamp {
                    path,
                    len: meta.len(),
                    modified: meta.modified().ok(),
                })
            })
            .collect();
        stamps.sort_by(|a, b| a.path.cmp(&b.path));
        if !stamps.is_empty() {
            out.insert(id, stamps);
        }
    }
    out
}

fn diff_connection_logs(
    prev: &mut BTreeMap<String, Vec<LogStamp>>,
    current: BTreeMap<String, Vec<LogStamp>>,
) -> Vec<String> {
    let mut changed = Vec::new();
    for (id, stamps) in &current {
        if prev.get(id) != Some(stamps) {
            changed.push(id.clone());
        }
    }
    *prev = current;
    changed
}

/// The fallback without kqueue (Linux): polls machines, pending transfers,
/// remote servers, and connection log changes on a steady interval.
fn poll(app: &AppHandle) {
    let shared = app.state::<Shared>();
    let mut pruned = Instant::now();
    let mut server_polled = Instant::now();
    let mut tool_sync = ToolSyncTracker::default();
    let mut seen_logs = snapshot_connection_logs(&shared.core);
    loop {
        shared.machines.publish(app, &shared.core, &Scope::All);
        shared.pending_transfers.sync_from_disk(app, &shared.core, true);
        tool_sync.sync(app, &shared, None);
        for id in diff_connection_logs(&mut seen_logs, snapshot_connection_logs(&shared.core)) {
            let _ = tauri::Emitter::emit_to(
                app,
                crate::window::MAIN,
                CONNECTIONS_EVENT,
                ConnectionsChanged { id },
            );
        }
        if server_polled.elapsed() >= SERVER_POLL_EVERY {
            crate::server_poll::tick(app, &shared);
            server_polled = Instant::now();
        }
        if pruned.elapsed() > PRUNE_EVERY {
            crate::settings::prune_logs(&shared.core);
            pruned = Instant::now();
        }
        std::thread::sleep(POLL_EVERY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_connection_logs_emits_only_when_log_grows_or_appears() {
        let mut prev = BTreeMap::new();
        let t1 = SystemTime::UNIX_EPOCH + Duration::from_secs(10);
        let t2 = SystemTime::UNIX_EPOCH + Duration::from_secs(20);
        let first = BTreeMap::from([(
            "alpha".to_owned(),
            vec![LogStamp {
                path: PathBuf::from("/run/alpha/net.log"),
                len: 100,
                modified: Some(t1),
            }],
        )]);
        assert_eq!(diff_connection_logs(&mut prev, first.clone()), vec!["alpha"]);
        assert!(diff_connection_logs(&mut prev, first).is_empty());

        let grown = BTreeMap::from([(
            "alpha".to_owned(),
            vec![LogStamp {
                path: PathBuf::from("/run/alpha/net.log"),
                len: 240,
                modified: Some(t2),
            }],
        )]);
        assert_eq!(diff_connection_logs(&mut prev, grown), vec!["alpha"]);
    }
}
