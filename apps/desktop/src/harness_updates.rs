//! Harnesses updated on their own (ADR 0011), while Settings → Machines keeps
//! «Update AI agents automatically» on: after a machine the app started is up,
//! and again every while for each running machine, so one that was in use
//! installs once no session runs from it, and machines that kept running while
//! the app updated meet the newer catalog it brought. On threads of their own:
//! the start and the person's sessions never wait for them. Nothing is tried
//! where nothing leaves the machine, nor for a harness whose download host the
//! exit is known to refuse, nor for one a session runs from. What failed stays
//! here, in memory, for the Providers row's quiet line until that harness
//! installs; the page hears when a run changed something.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use anclav_app::{ProfileStore, RuntimeStatus, StartOutcome, UpdateOutcome};
use anclav_domain::{Harness, ProfileId};
use anclav_ssh::SshShell;
use serde::Serialize;
use tauri::{Emitter, Manager};
use crate::AppHandle;

use crate::Shared;
use crate::error::{CommandError, CommandResult};
use crate::harnesses::HarnessesView;
use crate::off_main;
use crate::settings::{AppSettingsView, view};

/// A run of updates ended having changed something; carries [`Updated`].
pub const HARNESSES_EVENT: &str = "harnesses";
/// The first look at the running machines after the app starts.
const FIRST_SWEEP: Duration = Duration::from_secs(2 * 60);
/// How often the running machines are looked at again.
const SWEEP_EVERY: Duration = Duration::from_secs(30 * 60);

#[derive(Debug, Clone, Serialize)]
pub struct Updated {
    pub id: String,
    pub view: HarnessesView,
}

/// The last automatic update's failure per profile and harness, and the
/// profiles a run of updates is under way for.
#[derive(Debug, Default)]
pub struct UpdateFailures {
    failed: Mutex<HashMap<String, BTreeMap<Harness, CommandError>>>,
    running: Mutex<HashSet<String>>,
}

/// One profile's run of updates; the next may start once it is dropped.
struct Turn<'a> {
    of: &'a UpdateFailures,
    id: String,
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        let mut running = self.of.running.lock().unwrap_or_else(PoisonError::into_inner);
        running.remove(&self.id);
    }
}

impl UpdateFailures {
    pub fn get(&self, id: &str, harness: Harness) -> Option<CommandError> {
        let all = self.failed.lock().unwrap_or_else(PoisonError::into_inner);
        all.get(id).and_then(|m| m.get(&harness)).cloned()
    }

    /// `id`'s turn, unless a run for it is under way already.
    fn begin(&self, id: &str) -> Option<Turn<'_>> {
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        running.insert(id.to_owned()).then(|| Turn {
            of: self,
            id: id.to_owned(),
        })
    }

    fn set(&self, id: &str, harness: Harness, failure: Option<CommandError>) {
        let mut all = self.failed.lock().unwrap_or_else(PoisonError::into_inner);
        let of_profile = all.entry(id.to_owned()).or_default();
        match failure {
            Some(e) => of_profile.insert(harness, e),
            None => of_profile.remove(&harness),
        };
    }

    /// The harness installed since (the person's «Update» or «Retry»).
    pub fn clear(&self, id: &str, harness: Harness) {
        self.set(id, harness, None);
    }
}

/// Updates the machine's harnesses in the background, when the setting is on,
/// once it has just booted.
pub fn after_start(app: &AppHandle, id: &ProfileId, outcome: &StartOutcome) {
    if !matches!(outcome, StartOutcome::Started { .. }) {
        return;
    }
    let (app, id) = (app.clone(), id.clone());
    let _ = std::thread::Builder::new()
        .name("harness updates".into())
        .spawn(move || run(&app, &app.state::<Shared>(), &id));
}

/// Looks at the running machines every [`SWEEP_EVERY`], the first time
/// [`FIRST_SWEEP`] after the app starts. Skipped in test copies.
pub fn start_sweep(app: AppHandle) {
    if crate::window::test_copy() {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("harness update sweep".into())
        .spawn(move || {
            std::thread::sleep(FIRST_SWEEP);
            loop {
                sweep(&app);
                std::thread::sleep(SWEEP_EVERY);
            }
        });
    if let Err(e) = spawned {
        eprintln!("anclav: harness update sweep did not start: {e}");
    }
}

fn sweep(app: &AppHandle) {
    let shared = app.state::<Shared>();
    if !shared.core.settings().is_ok_and(|s| s.update_harnesses) {
        return;
    }
    let Ok(profiles) = shared.core.profiles.list() else {
        return;
    };
    for profile in profiles {
        let running = matches!(
            shared.core.runtime.reported_status_for(&profile),
            Ok(RuntimeStatus::Running { .. })
        );
        if running && !profile.harnesses.is_empty() {
            run(app, &shared, &profile.id);
        }
    }
}

/// Broadcasts a fresh [`HarnessesView`] to the main window (`HARNESSES_EVENT`).
pub(crate) fn emit_harnesses_updated(app: &AppHandle, id: &ProfileId, view: &HarnessesView) {
    let updated = Updated {
        id: id.to_string(),
        view: view.clone(),
    };
    let _ = app.emit_to(crate::window::MAIN, HARNESSES_EVENT, &updated);
}

fn run(app: &AppHandle, shared: &Shared, id: &ProfileId) {
    let Some(_turn) = shared.harness_updates.begin(id.as_str()) else {
        return;
    };
    let core = &shared.core;
    let on = core.settings().is_ok_and(|s| s.update_harnesses);
    let shell = SshShell {
        ssh: &core.ssh,
        runtime: &core.runtime,
        keys: &core.keys,
    };
    let log = |what: &str, e: &dyn std::fmt::Display| {
        let _ = crate::app_log::append(&core.layout.app_log(), what, &e.to_string());
    };
    // The exit's last check speaks for a host it refuses (ADR 0022).
    let refused = shared.reaches.refused(id.as_str());
    let done = match core.harnesses().update_due(&shell, id, on, &refused) {
        Ok(done) => done,
        Err(e) => return log("update harnesses", &e),
    };
    if done.is_empty() {
        return;
    }
    for u in done {
        let title = u.harness.title();
        let failure = match u.outcome {
            UpdateOutcome::Failed(e) => {
                log(&format!("update {}", u.harness.id()), &e);
                crate::events::harness_failed(app, core, id, title, &e);
                Some(CommandError::from(e))
            }
            UpdateOutcome::Updated(done) => {
                let kind = anclav_domain::EventKind::HarnessUpdated;
                crate::events::harness(app, core, id, kind, title, Some(done.version));
                None
            }
            UpdateOutcome::InUse => None,
        };
        shared.harness_updates.set(id.as_str(), u.harness, failure);
    }
    if let Ok(view) = crate::harnesses::view(shared, id) {
        emit_harnesses_updated(app, id, &view);
    }
}

#[tauri::command]
pub async fn set_update_harnesses(app: AppHandle, on: bool) -> CommandResult<AppSettingsView> {
    off_main::run(app, move |_, shared| {
        let core = &shared.core;
        core.settings.update(|s| s.update_harnesses = on)?;
        view(core)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_run_of_updates_per_profile_at_a_time() {
        let updates = UpdateFailures::default();
        let turn = updates.begin("shop").unwrap();
        assert!(
            updates.begin("shop").is_none(),
            "the sweep waits for the start's run"
        );
        assert!(
            updates.begin("research").is_some(),
            "another profile runs beside it"
        );
        drop(turn);
        assert!(updates.begin("shop").is_some(), "the next run may start");
    }
}
