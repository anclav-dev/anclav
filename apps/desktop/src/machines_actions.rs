//! Machine lifecycle actions (start, stop, restart, exit check, profile list)
//! extracted from `machines.rs`.

use anclav_app::{MachinePhase, PersonDid, RuntimeStatus, StartOutcome};
use anclav_domain::{Location, ProfileId};
use tauri::{AppHandle, Emitter, Manager};

use super::{MACHINE_ERROR_EVENT, MachineError};
use crate::Shared;
use crate::error::{CommandError, CommandResult};
use crate::off_main;
use crate::profile_rows::Scope;
use crate::views::{self, Doing, ProfileSummary};

/// What the page asks of a machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Start,
    Stop,
    /// Stop, then start: a machine started by an older version of Anclav
    /// comes up on this one (shown as starting all along).
    Restart,
}

/// Runs a start, stop or restart on a thread of its own; the page learns the
/// outcome from [`super::PROFILES_EVENT`] and, when it failed, [`MACHINE_ERROR_EVENT`].
fn run(app: &AppHandle, shared: &Shared, id: String, action: Action) -> CommandResult<()> {
    let pid = begin(app, shared, &id, action)?;
    let worker = app.clone();
    std::thread::spawn(move || {
        let _ = carry_out(&worker, &worker.state::<Shared>(), &id, &pid, action);
    });
    Ok(())
}

/// Makes sure the machine runs and is ready, on the caller's thread (never the
/// window's): waits for a start or stop the app is making, then starts it if it
/// is stopped (the page sees it starting, as with «Start») or waits for one
/// that boots.
pub fn ensure_running(app: &AppHandle, shared: &Shared, id: &str) -> CommandResult<()> {
    shared.machines.wait_idle(id);
    let pid = views::profile_id(id)?;
    shared.core.prepare_secrets();
    match shared.core.machines().status(&pid)? {
        RuntimeStatus::Running {
            phase: MachinePhase::Ready,
            ..
        } => Ok(()),
        RuntimeStatus::Running { .. } => Ok(shared.core.machines().wait_ready(&pid)?),
        RuntimeStatus::Stopped { .. } => {
            let pid = begin(app, shared, id, Action::Start)?;
            carry_out(app, shared, id, &pid, Action::Start)
        }
    }
}

/// Checks the action can be made and marks the machine as being started or
/// stopped.
fn begin(app: &AppHandle, shared: &Shared, id: &str, action: Action) -> CommandResult<ProfileId> {
    let pid = views::profile_id(id)?;
    let profile = shared.core.profile(id)?;
    let doing = if action == Action::Stop {
        Doing::Stopping
    } else {
        // Server profiles run the server's VMM, not the local one.
        if matches!(profile.location, Location::Local) {
            shared.core.check_vmm()?;
        }
        shared.core.prepare_secrets();
        Doing::Starting
    };
    shared.machines.begin(id, doing)?;
    shared.machines.publish(app, &shared.core, &Scope::one(id));
    Ok(pid)
}

/// Makes the action [`begin`] marked; the page hears how it went.
fn carry_out(
    app: &AppHandle,
    shared: &Shared,
    id: &str,
    pid: &ProfileId,
    action: Action,
) -> CommandResult<()> {
    let machines = shared.core.machines();
    // Whether the machine moved (a start of one already up did not).
    let started = |outcome: StartOutcome| {
        crate::harness_updates::after_start(app, pid, &outcome);
        matches!(outcome, StartOutcome::Started { .. })
    };
    let on_battery = shared.power.on_battery();
    let result = match action {
        Action::Start => shared.core.start_machine(pid, on_battery).map(started),
        Action::Stop => machines.stop(pid).map(|()| true),
        Action::Restart => shared.core.restart_machine(pid, on_battery).map(started),
    };
    // Before `end`: the next read of the machine must find it said already.
    let did = match (&result, action) {
        (Ok(false), _) | (Err(_), Action::Stop) => None,
        (Ok(true), Action::Start) => Some(PersonDid::Started),
        (Ok(true), Action::Stop) => Some(PersonDid::Stopped),
        (Ok(true), Action::Restart) => Some(PersonDid::Restarted),
        (Err(e), _) => Some(PersonDid::StartFailed(e.to_string())),
    };
    if let Some(did) = did {
        crate::events::person(app, &shared.core, pid, did);
    }
    shared.machines.end(id);
    if result.is_ok() {
        crate::servers_autostart::after_machine_action(app, &shared.core, pid, action == Action::Stop);
        if action != Action::Stop {
            crate::reach::refresh(app, pid);
        }
    }
    let result = result.map(|_| ()).map_err(CommandError::from);
    if let Err(error) = &result {
        let _ = crate::app_log::append(
            &shared.core.layout.app_log(),
            &format!("{action:?}"),
            &error.to_string(),
        );
        let err = MachineError {
            id: id.to_owned(),
            error: error.clone(),
        };
        let _ = app.emit_to(crate::window::MAIN, MACHINE_ERROR_EVENT, &err);
        let _ = app.emit_to(crate::tray::LABEL, MACHINE_ERROR_EVENT, &err);
    }
    shared.machines.publish(app, &shared.core, &Scope::one(id));
    if result.is_ok() && action == Action::Stop {
        shared.pressure.invalidate();
    }
    result
}

/// Starts a profile machine in the background without blocking the caller.
pub(crate) fn start_background(app: &AppHandle, shared: &Shared, id: String) -> CommandResult<()> {
    run(app, shared, id, Action::Start)
}

/// Stops a profile machine in the background without blocking the caller.
pub(crate) fn stop_background(app: &AppHandle, shared: &Shared, id: String) -> CommandResult<()> {
    run(app, shared, id, Action::Stop)
}

#[tauri::command]
pub async fn start_machine(app: AppHandle, id: String) -> CommandResult<()> {
    off_main::run(app, move |app, shared| run(app, shared, id, Action::Start)).await
}

#[tauri::command]
pub async fn restart_machine(app: AppHandle, id: String) -> CommandResult<()> {
    off_main::run(app, move |app, shared| run(app, shared, id, Action::Restart)).await
}

#[tauri::command]
pub async fn stop_machine(app: AppHandle, id: String) -> CommandResult<()> {
    off_main::run(app, move |app, shared| run(app, shared, id, Action::Stop)).await
}

/// Has the running machine check its exit again; changes arrive via the list.
#[tauri::command]
pub async fn check_exit(app: AppHandle, id: String) -> CommandResult<()> {
    off_main::run(app, move |_, shared| {
        let profile = shared.core.profile(&id)?;
        shared.core.machines().check_exit(&profile.id)?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn list_profiles(app: AppHandle) -> CommandResult<Vec<ProfileSummary>> {
    // Serve directly from the kqueue-maintained cache once initialized; the
    // first call populates it with a full scan.
    off_main::run(app, |app, shared| {
        let (list, server_ids) = if let Some(cached) = shared.machines.cached_list() {
            cached
        } else {
            let list = shared.machines.publish(app, &shared.core, &Scope::All);
            let servers = shared.machines.server_ids();
            (list, servers)
        };
        shared.machines.refresh_server_ids(app, server_ids);
        Ok(list)
    })
    .await
}
