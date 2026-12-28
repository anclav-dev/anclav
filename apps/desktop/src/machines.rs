//! Starting and stopping machines off the main thread, and keeping the page's
//! view of every machine current ([`Machines::publish`]).

#[path = "machines_actions.rs"]
mod actions;

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::Serialize;
use tauri::{Emitter, Manager};
use crate::AppHandle;

use anclav_app::{ActivityLog, AppError, LocalCrypt, ProfileStore, RuntimeStatus};
#[cfg(test)]
use anclav_domain::Location;
use anclav_domain::{IdleState, IdleStatus, Profile, ProfileId};

use crate::Shared;
use crate::core::Core;
use crate::error::{CommandError, CommandResult};
use crate::machine_busy::{Busy, BusyMarks};
use crate::ports::PortView;
use crate::profile_rows::{self, PublishBatch, Row, Rows, Scope, machines_moved};
use crate::project_views::ProjectView;
use crate::views::{self, CheckView, Doing, ProfileSummary};

#[allow(
    clippy::wildcard_imports,
    reason = "re-exports Tauri command macro helpers alongside commands for lib.rs"
)]
pub use actions::*;

/// The profile list changed; carries the whole list.
pub const PROFILES_EVENT: &str = "profiles";
/// A start or stop failed; carries the profile and the error.
pub const MACHINE_ERROR_EVENT: &str = "machine-error";
/// A profile's projects or their sync changed; carries [`ProjectsChanged`].
pub const PROJECTS_EVENT: &str = "projects";
/// A profile's detected/forwarded/pinned ports changed; carries [`PortsChanged`].
pub const PORTS_EVENT: &str = "ports";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineError {
    pub id: String,
    #[serde(flatten)]
    pub error: CommandError,
}

/// One profile's projects, when their sync moved (also sent on a change).
#[derive(Debug, Clone, Serialize)]
pub struct ProjectsChanged {
    pub id: String,
    pub projects: Vec<ProjectView>,
}

/// One profile's listening, forwarded, or pinned ports when they change.
#[derive(Debug, Clone, Serialize)]
pub struct PortsChanged {
    pub id: String,
    pub ports: Vec<PortView>,
}

#[derive(Debug, Default)]
pub struct Machines {
    busy: BusyMarks,
    /// Serializes `publish` writers without holding `rows` during disk I/O.
    publishing: Mutex<()>,
    /// What the page was last told, so it hears only of changes.
    rows: Mutex<Rows>,
    checks: Mutex<HashMap<String, CheckView>>,
    failures: crate::app_log::Failures,
    /// Server profiles with a background status refresh already in flight.
    refreshing: Mutex<HashSet<String>>,
    /// Local encrypted profiles with an idle container detach already in flight.
    detaching: Mutex<HashSet<String>>,
    /// Profiles currently in `IdleState::Grace` so OS grace notifications edge-trigger once.
    grace_notified: Mutex<HashSet<String>>,
    /// Host-tracked auto-stop reason per profile (`None` = confirmed manual/none; absent = cold start).
    auto_stopped: Mutex<HashMap<String, Option<views::AutoStop>>>,
    /// When every server profile was last asked about its machine.
    pub(crate) server_sweep: crate::server_poll::ServerSweep,
}

fn main_window_focused(app: &AppHandle) -> bool {
    app.get_webview_window(crate::window::MAIN)
        .and_then(|w| w.is_focused().ok())
        == Some(true)
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Machines {
    pub fn doing(&self, id: &str) -> Option<Doing> {
        self.busy.doing(id)
    }

    /// Marks the machine as being started or stopped by the app; one at a time.
    /// The mark goes with the returned guard.
    pub(super) fn begin(&self, id: &str, doing: Doing) -> CommandResult<Busy> {
        self.busy.begin(id, doing)
    }

    /// Waits until a start or stop the app is making of the machine ends.
    pub(super) fn wait_idle(&self, id: &str) {
        self.busy.wait_idle(id);
    }

    pub fn check(&self, id: &str) -> Option<CheckView> {
        locked(&self.checks).get(id).cloned()
    }

    pub fn set_check(&self, id: &str, check: CheckView) {
        locked(&self.checks).insert(id.to_owned(), check);
    }

    /// Non-stopped local profile ids from the kqueue-maintained cache, or `None`
    /// before the first full listing.
    pub fn running_local_ids(&self) -> Option<Vec<ProfileId>> {
        locked(&self.rows).running_local_ids()
    }

    /// Non-stopped local profile `(id, name)` pairs from the cache, or `None`
    /// before the first full listing.
    pub fn running_local_profiles(&self) -> Option<Vec<(ProfileId, String)>> {
        locked(&self.rows).running_local_profiles()
    }

    /// Server profiles whose machine is not stopped, from the cache; `None`
    /// before the first full listing.
    pub fn live_server_ids(&self) -> Option<Vec<ProfileId>> {
        locked(&self.rows).live_server_ids()
    }

    /// Whether the profile's browser runs, from the cache (its row as last told).
    pub fn browser_runs(&self, id: &str) -> bool {
        locked(&self.rows).browser_runs(id)
    }

    /// Cached summaries and server ids once the cache is initialized.
    pub fn cached_list(&self) -> Option<(Vec<ProfileSummary>, Vec<ProfileId>)> {
        let rows = locked(&self.rows);
        rows.initialized().then(|| (rows.list(), rows.server_ids()))
    }

    /// Edge-triggers `IdleState::Grace` per profile: returns `true` only when
    /// `id` freshly enters `Grace`, and clears it when leaving `Grace` or stopping.
    pub(crate) fn track_grace(&self, id: &str, in_grace: bool) -> bool {
        let mut set = locked(&self.grace_notified);
        if in_grace {
            set.insert(id.to_owned())
        } else {
            set.remove(id);
            false
        }
    }

    pub(crate) fn set_auto_stopped(&self, id: &str, stop: views::AutoStop) {
        locked(&self.auto_stopped).insert(id.to_owned(), Some(stop));
    }

    pub(crate) fn clear_auto_stopped(&self, id: &str) {
        locked(&self.auto_stopped).insert(id.to_owned(), None);
    }

    pub(crate) fn forget_auto_stopped(&self, id: &str) {
        locked(&self.auto_stopped).remove(id);
    }

    pub(crate) fn prune_auto_stopped(&self, live: &[ProfileSummary]) {
        locked(&self.auto_stopped).retain(|id, _| live.iter().any(|p| p.id == *id));
    }

    /// Populates `stop_reason`, `stop_battery_percent`, and `stopped_idle` on `summary`.
    pub(crate) fn apply_stop_reason(&self, core: &Core, id: &ProfileId, summary: &mut ProfileSummary) {
        apply_stop_reason(&self.auto_stopped, core, id, summary);
    }

    /// A profile's row from its last reported status (never waking a VMM or
    /// blocking on SSH). Records status transitions into machine events.
    fn row(&self, app: &AppHandle, core: &Core, profile: &Profile, batch: &mut PublishBatch) -> Row {
        let status = core
            .runtime
            .reported_status_for(profile)
            .map_err(|e| AppError::at("machine status", e));
        let (mut image_older, mut browser_cap) = (false, views::BrowserCap::default());
        if let Ok(s) = &status {
            let booted = matches!(s, RuntimeStatus::Running { .. })
                .then(|| core.profiles.state(&profile.id).ok())
                .flatten();
            let pure_image_older = profile_rows::image_older(booted.as_ref(), batch.current_image.as_ref());
            let browser_stale = profile_rows::browser_override_stale(
                profile,
                booted.as_ref(),
                batch.active_browser_override.as_deref(),
            );
            image_older = pure_image_older || browser_stale;
            browser_cap = core
                .browser()
                .capability_with(profile, s, booted.as_ref(), batch.current_image.as_ref())
                .into();
            let doing = self.doing(profile.id.as_str()).is_some();
            if matches!(s, RuntimeStatus::Stopped { .. })
                && !doing
                && profile.location.is_local()
                && profile.encrypted
                && core.local_crypt.is_mounted(&profile.id)
            {
                self.reconcile_local_crypt(app, &profile.id);
            }
            let recorded = core.events.look_events_with_source(&profile.id, s, pure_image_older, doing, || {
                anclav_store_fs::take_start_source(&core.layout, &profile.id)
            });
            if let Ok(outcome) = &recorded {
                app.state::<Shared>().notifier.on_events(profile, s, &outcome.events);
            }
            let in_grace = !doing
                && matches!(
                    s,
                    RuntimeStatus::Running {
                        idle: Some(IdleStatus {
                            state: IdleState::Grace,
                            ..
                        }),
                        ..
                    }
                );
            if self.track_grace(profile.id.as_str(), in_grace) && !main_window_focused(app) {
                app.state::<Shared>().notifier.on_idle_grace(profile);
            }
            crate::events::told(app, core, &profile.id, recorded.map(|o| o.changed));
        } else {
            self.track_grace(profile.id.as_str(), false);
        }
        let mut row = profile_rows::row_of(profile, status, self.doing(profile.id.as_str()));
        row.summary.exit = views::exit_kind_for(&profile.exit, batch.saved_proxy(core, &profile.exit));
        row.summary.image_older = image_older;
        row.summary.browser_cap = browser_cap;
        row.summary.server_name = batch.server_name(core, &profile.location);
        row.summary.last_used = core.logs.activity(&profile.id).ok().and_then(|a| a.last_used);
        self.apply_stop_reason(core, &profile.id, &mut row.summary);
        let log = core.layout.app_log();
        let id = profile.id.as_str();
        self.failures.note(&log, id, row.failure.as_deref());
        for p in &row.projects {
            let detail = p.error.as_ref().and_then(|e| e.params.get("detail"));
            self.failures
                .note(&log, &format!("{id}/{}", p.name), detail.map(String::as_str));
        }
        row
    }

    /// Row with unseen browser-page sign when the browser window is closed.
    fn seen_row(&self, app: &AppHandle, core: &Core, profile: &Profile, batch: &mut PublishBatch) -> Row {
        let mut row = self.row(app, core, profile, batch);
        let id = profile.id.as_str();
        let browser = &mut row.summary.browser;
        let open = app
            .get_webview_window(&crate::browser_window::label(id))
            .is_some()
            || app.state::<Shared>().browsers.is_embedded(id);
        browser.waiting |= app
            .state::<Shared>()
            .browsers
            .page_unseen(id, browser.opened, open);
        row
    }

    /// Reads again the profiles `scope` names and tells the page what changed.
    /// Writers serialize on `self.publishing` while keeping `self.rows` briefly
    /// locked so cached readers never block on disk I/O.
    pub fn publish(&self, app: &AppHandle, core: &Core, scope: &Scope) -> Vec<ProfileSummary> {
        let _publishing = locked(&self.publishing);
        let need_all = matches!(scope, Scope::All) || !locked(&self.rows).initialized();
        let mut batch = PublishBatch::load(core);
        let mut all_rows = need_all
            .then(|| {
                core.profile_service().list().ok().map(|all| {
                    all.iter()
                        .map(|p| (p.id.to_string(), self.seen_row(app, core, p, &mut batch)))
                        .collect::<Vec<_>>()
                })
            })
            .flatten();
        let mut one_rows: HashMap<String, Option<Row>> = match (need_all, scope) {
            (false, Scope::Only(ids)) => ids
                .iter()
                .map(|id| {
                    let row = ProfileId::try_from(id.as_str())
                        .ok()
                        .and_then(|pid| core.profile_service().get(&pid).ok())
                        .map(|p| self.seen_row(app, core, &p, &mut batch));
                    (id.clone(), row)
                })
                .collect(),
            _ => HashMap::new(),
        };
        let (before, news, current) = {
            let mut rows = locked(&self.rows);
            let before = rows.list();
            let applied = if need_all { &Scope::All } else { scope };
            let news = rows.refresh(applied, || all_rows.take(), |id| one_rows.remove(id).flatten());
            (before, news, rows.list())
        };
        for (id, projects) in news.projects {
            let _ = app.emit_to(
                crate::window::MAIN,
                PROJECTS_EVENT,
                &ProjectsChanged { id, projects },
            );
        }
        for (id, ports) in news.ports {
            let _ = app.emit_to(crate::window::MAIN, PORTS_EVENT, &PortsChanged { id, ports });
        }
        if let Some(now) = news.profiles {
            crate::servers_autostart::prune_removed(app, core, &before, &now);
            if machines_moved(&before, &now) {
                crate::agent_ssh::refresh(core);
            }
            locked(&self.checks).retain(|id, _| {
                now.iter()
                    .any(|p| p.id == *id && p.state == views::ProfileState::Running)
            });
            locked(&self.grace_notified).retain(|id| {
                now.iter()
                    .any(|p| p.id == *id && p.idle.is_some_and(|i| i.state == IdleState::Grace))
            });
            self.prune_auto_stopped(&now);
            let _ = app.emit_to(crate::window::MAIN, PROFILES_EVENT, &now);
            let _ = app.emit_to(crate::tray::LABEL, PROFILES_EVENT, &now);
            crate::browser_window::after_publish(app, &now);
            crate::process_window::after_publish(app, &now);
        }
        current
    }

    /// Queries each server profile's live status off-thread, then publishes it.
    pub fn refresh_server_ids(&self, app: &AppHandle, server_ids: Vec<ProfileId>) {
        for pid in server_ids {
            let id = pid.to_string();
            if !locked(&self.refreshing).insert(id.clone()) {
                continue;
            }
            let (worker, key) = (app.clone(), id.clone());
            let spawned = std::thread::Builder::new().spawn(move || {
                crate::servers_autostart::refresh_server_profile(&worker, &pid, &key);
            });
            if spawned.is_err() {
                locked(&self.refreshing).remove(&id);
            }
        }
    }

    pub(super) fn server_ids(&self) -> Vec<ProfileId> {
        locked(&self.rows).server_ids()
    }

    pub(crate) fn finish_server_refresh(&self, key: &str) {
        locked(&self.refreshing).remove(key);
    }

    /// Detaches an idle mounted local encrypted container off-thread once per profile.
    fn reconcile_local_crypt(&self, app: &AppHandle, pid: &ProfileId) {
        let key = pid.to_string();
        if !locked(&self.detaching).insert(key.clone()) {
            return;
        }
        let worker = app.clone();
        let target = pid.clone();
        let spawned = std::thread::Builder::new().spawn(move || {
            let shared = worker.state::<Shared>();
            if shared.machines.doing(&key).is_none() {
                shared.core.detach_if_stopped(&target);
            }
            locked(&shared.machines.detaching).remove(&key);
        });
        if spawned.is_err() {
            locked(&self.detaching).remove(pid.as_str());
        }
    }
}

#[cfg(test)]
#[path = "machines_tests.rs"]
mod tests;
