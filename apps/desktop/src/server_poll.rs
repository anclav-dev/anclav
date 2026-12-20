//! Asking the person's servers about their machines while the app runs (ADR
//! 0019, Phase 6). Each ask of a stopped machine is an ssh command run on its
//! server; a running machine answers over its already open connection. So a
//! periodic tick asks only about machines that are not stopped: that notices
//! one stopping on the server (idle auto-stop, a crash) and a server reboot
//! (its forwarded sockets break, and the helper's answer carries the new
//! `boot_id`). A stopped machine changes only by a start, which this app
//! sees when it makes it; one started elsewhere (the command line, another
//! computer) shows once a window of the app comes to the front, which asks
//! about every server profile again, at most once per [`SWEEP_EVERY`].
//! Servers with nothing running get no traffic, so their ssh connection ends
//! by itself.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use anclav_app::ProfileStore;
use anclav_domain::ProfileId;
use tauri::Manager;
use crate::AppHandle;

use crate::Shared;

/// How often running server machines are asked for their state. Not slowed
/// while every window is hidden: it carries the idle-stop warning, which is
/// shown as a system notification exactly then.
pub const TICK_EVERY: Duration = Duration::from_secs(30);
/// At most this often a window coming to the front asks about every server
/// profile, stopped ones included.
pub const SWEEP_EVERY: Duration = Duration::from_secs(30);

/// When every server profile was last asked about its machine.
#[derive(Debug, Default)]
pub struct ServerSweep {
    last: Mutex<Option<Instant>>,
}

impl ServerSweep {
    /// Whether a sweep of every server profile is due at `now`; a due one is
    /// recorded as made.
    pub fn take(&self, now: Instant) -> bool {
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        let due = last.is_none_or(|at| now.saturating_duration_since(at) >= SWEEP_EVERY);
        if due {
            *last = Some(now);
        }
        due
    }

    /// Records a sweep made elsewhere (the page listing the profiles).
    pub fn note(&self, now: Instant) {
        *self.last.lock().unwrap_or_else(PoisonError::into_inner) = Some(now);
    }
}

/// The server profiles a periodic tick asks about: those whose machine is not
/// stopped, or every one (read from disk) before the first listing.
fn tick_targets(live: Option<Vec<ProfileId>>, all: impl FnOnce() -> Vec<ProfileId>) -> Vec<ProfileId> {
    live.unwrap_or_else(all)
}

/// The periodic tick (from [`crate::follow`]).
pub fn tick(app: &AppHandle, shared: &Shared) {
    let ids = tick_targets(shared.machines.live_server_ids(), || {
        shared
            .core
            .profiles
            .list()
            .unwrap_or_default()
            .into_iter()
            .filter(|p| !p.location.is_local())
            .map(|p| p.id)
            .collect()
    });
    if !ids.is_empty() {
        shared.machines.refresh_server_ids(app, ids);
    }
}

/// A window of the app came to the front: every server profile is asked
/// about, unless that was done a moment ago. Runs on the main thread, so it
/// reads only the cache and leaves the asking to the refresh's threads.
pub fn on_focus(app: &AppHandle) {
    let shared = app.state::<Shared>();
    let Some((_, ids)) = shared.machines.cached_list() else {
        return;
    };
    if !ids.is_empty() && shared.machines.server_sweep.take(Instant::now()) {
        shared.machines.refresh_server_ids(app, ids);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pid(name: &str) -> ProfileId {
        ProfileId::try_from(name).unwrap()
    }

    #[test]
    fn a_tick_asks_only_about_live_machines_once_the_list_is_known() {
        let live = vec![pid("run")];
        let asked = tick_targets(Some(live.clone()), || unreachable!("the disk is not read"));
        assert_eq!(asked, live);
        assert!(tick_targets(Some(Vec::new()), || vec![pid("off")]).is_empty());
        assert_eq!(tick_targets(None, || vec![pid("off")]), vec![pid("off")]);
    }

    #[test]
    fn a_sweep_of_every_server_profile_comes_at_most_once_per_period() {
        let sweep = ServerSweep::default();
        let start = Instant::now();
        assert!(sweep.take(start));
        assert!(!sweep.take(start + SWEEP_EVERY / 2));
        assert!(sweep.take(start + SWEEP_EVERY));
        sweep.note(start + SWEEP_EVERY * 2);
        assert!(!sweep.take(start + SWEEP_EVERY * 2 + Duration::from_secs(1)));
    }
}
