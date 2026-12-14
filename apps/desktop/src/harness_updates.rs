//! Harnesses updated on their own after a machine the app started is up
//! (ADR 0011), while Settings → Machines keeps «Update agents automatically» on.
//! On a thread of its own: the start and the person's sessions never wait for
//! it. Nothing is tried where nothing leaves the machine, nor for a harness
//! whose download host the exit is known to refuse. What failed stays here, in memory, for the Providers row's quiet line
//! until that harness installs; the page hears when a run changed something.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, PoisonError};

use anclav_app::{StartOutcome, UpdateOutcome};
use anclav_domain::{Harness, ProfileId};
use anclav_ssh::SshShell;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::Shared;
use crate::error::{CommandError, CommandResult};
use crate::harnesses::HarnessesView;
use crate::off_main;
use crate::settings::{AppSettingsView, view};

/// A run of updates ended having changed something; carries [`Updated`].
pub const HARNESSES_EVENT: &str = "harnesses";

#[derive(Debug, Clone, Serialize)]
pub struct Updated {
    pub id: String,
    pub view: HarnessesView,
}

/// The last automatic update's failure per profile and harness.
#[derive(Debug, Default)]
pub struct UpdateFailures(Mutex<HashMap<String, BTreeMap<Harness, CommandError>>>);

impl UpdateFailures {
    pub fn get(&self, id: &str, harness: Harness) -> Option<CommandError> {
        let all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.get(id).and_then(|m| m.get(&harness)).cloned()
    }

    fn set(&self, id: &str, harness: Harness, failure: Option<CommandError>) {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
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

fn run(app: &AppHandle, shared: &Shared, id: &ProfileId) {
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
        let updated = Updated {
            id: id.to_string(),
            view,
        };
        let _ = app.emit_to(crate::window::MAIN, HARNESSES_EVENT, &updated);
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
