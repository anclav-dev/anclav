//! A profile's «Events» (ADR 0026): what happened to its machine, kept by the
//! core's journal (`Core::events`) and read by the page's Overview. Each place
//! that learns of something records it here; the page is told the list changed
//! (`EVENTS_EVENT`) and reads it again, so it follows without a timer. Keeping
//! an event never fails what the person asked for: a failure goes to `app.log`.

use anclav_app::{AppError, PersonDid, ReachResult, RuntimeStatus};
use anclav_domain::{EventKind, MachineEvent, Profile, ProfileId};
use serde::Serialize;
use tauri::Emitter;
use crate::AppHandle;

use crate::core::Core;
use crate::error::CommandResult;
use crate::off_main;

/// A profile's events changed: `{ id }`.
pub const EVENTS_EVENT: &str = "machine-events";

#[derive(Debug, Clone, Serialize)]
struct Changed<'a> {
    id: &'a str,
}

/// Tells the page the profile's events changed, when `recorded` says so.
pub fn told(app: &AppHandle, core: &Core, id: &ProfileId, recorded: Result<bool, AppError>) {
    match recorded {
        Ok(true) => {
            let _ = app.emit_to(crate::window::MAIN, EVENTS_EVENT, Changed { id: id.as_str() });
        }
        Ok(false) => {}
        Err(e) => {
            let _ = crate::app_log::append(&core.layout.app_log(), "keep an event", &e.to_string());
        }
    }
}

/// Keeps one event of something the app did and tells the page.
pub fn record(app: &AppHandle, core: &Core, id: &ProfileId, event: MachineEvent) {
    told(app, core, id, core.events.record(id, event).map(|()| true));
}

/// The person's start, stop or restart.
pub fn person(app: &AppHandle, core: &Core, id: &ProfileId, did: PersonDid) {
    told(app, core, id, core.events.person(id, did).map(|()| true));
}

/// Who is signed in now, by harness id.
pub fn accounts(app: &AppHandle, core: &Core, id: &ProfileId, signed_in: &[&str]) {
    told(app, core, id, core.events.accounts(id, signed_in));
}

/// A reach check's hosts: how many were needed and how many answered.
pub fn reach(app: &AppHandle, core: &Core, id: &ProfileId, needed: usize, open: usize) {
    let result = match (needed, open) {
        (_, 0) if needed > 0 => ReachResult::None,
        _ if open >= needed => ReachResult::All,
        _ => ReachResult::Some {
            blocked: needed - open,
        },
    };
    told(app, core, id, core.events.reach(id, result));
}

/// The profile's exit was changed: its kind only (the page shows where it
/// goes); `later` while the machine runs on the one it started with.
pub fn exit_changed(app: &AppHandle, core: &Core, profile: &Profile) {
    let running = matches!(
        core.runtime.reported_status_for(profile),
        Ok(RuntimeStatus::Running { .. })
    );
    let event = MachineEvent::new(EventKind::ExitChanged)
        .fact("exit", crate::views::exit_kind_with(&profile.exit, &core.proxies));
    let event = if running {
        event.fact("later", "yes")
    } else {
        event
    };
    record(app, core, &profile.id, event);
}

/// The profile's host build bridge mode was changed (`off`, `restricted`, or `full`);
/// `later` while the machine runs on the mode it started with.
pub fn host_build_changed(app: &AppHandle, core: &Core, profile: &Profile) {
    let event = host_build_changed_event(core, profile);
    record(app, core, &profile.id, event);
}

pub(crate) fn host_build_changed_event(core: &Core, profile: &Profile) -> MachineEvent {
    let running = matches!(
        core.runtime.reported_status_for(profile),
        Ok(RuntimeStatus::Running { .. })
    );
    let event = MachineEvent::new(EventKind::HostBuildChanged).fact("mode", profile.host_build_mode.as_str());
    if running {
        event.fact("later", "yes")
    } else {
        event
    }
}

/// A harness's install, update or removal by the person or by the app.
pub fn harness(
    app: &AppHandle,
    core: &Core,
    id: &ProfileId,
    kind: EventKind,
    harness: &str,
    version: Option<&str>,
) {
    let event = MachineEvent::new(kind).fact("harness", harness);
    let event = match version {
        Some(v) => event.fact("version", v),
        None => event,
    };
    record(app, core, id, event);
}

/// A harness that could not be installed or updated, with why.
pub fn harness_failed(
    app: &AppHandle,
    core: &Core,
    id: &ProfileId,
    harness: &str,
    why: &dyn std::fmt::Display,
) {
    let event = MachineEvent::new(EventKind::HarnessFailed)
        .fact("harness", harness)
        .detail(why.to_string());
    record(app, core, id, event);
}

/// The newest `limit` events of the profile, newest first.
#[tauri::command]
pub async fn machine_events(app: AppHandle, id: String, limit: usize) -> CommandResult<Vec<MachineEvent>> {
    off_main::run(app, move |_, shared| {
        let profile = shared.core.profile(&id)?;
        Ok(shared.core.events.list(&profile.id, limit)?)
    })
    .await
}
