//! Machine lifecycle actions (start, stop, restart, exit check, profile list)
//! extracted from `machines.rs`.

use std::collections::HashMap;
use std::sync::Mutex;

use anclav_app::{MachinePhase, MachineRuntime, PersonDid, ProfileStore, RuntimeStatus, StartOutcome};
use anclav_domain::{Location, ProfileId, PublicExit};
use tauri::{Emitter, Manager};
use crate::AppHandle;

use super::{MACHINE_ERROR_EVENT, MachineError, locked};
use crate::Shared;
use crate::core::Core;
use crate::error::{Code, CommandError, CommandResult};
use crate::machine_busy::Busy;
use crate::off_main;
use crate::profile_rows::Scope;
use crate::views::{self, Doing, ProfileSummary};

/// What the page (or host power policy) asks of a machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Start,
    Stop,
    StopLowBattery(u8),
    /// Stop, then start: a machine started by an older version of Anclav
    /// comes up on this one (shown as starting all along).
    Restart,
}

impl Action {
    fn is_stop(self) -> bool {
        matches!(self, Self::Stop | Self::StopLowBattery(_))
    }
}

/// Runs a start, stop or restart on a thread of its own; the page learns the
/// outcome from [`super::PROFILES_EVENT`] and, when it failed, [`MACHINE_ERROR_EVENT`].
fn run(app: &AppHandle, shared: &Shared, id: String, action: Action) -> CommandResult<()> {
    let (pid, busy) = begin(app, shared, &id, action)?;
    let worker = app.clone();
    std::thread::spawn(move || {
        let _ = carry_out(&worker, &worker.state::<Shared>(), &id, &pid, action, busy);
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
            let (pid, busy) = begin(app, shared, id, Action::Start)?;
            carry_out(app, shared, id, &pid, Action::Start, busy)
        }
    }
}

/// Checks the action can be made and marks the machine as being started or
/// stopped, while the returned mark lives.
fn begin(app: &AppHandle, shared: &Shared, id: &str, action: Action) -> CommandResult<(ProfileId, Busy)> {
    let pid = views::profile_id(id)?;
    let profile = shared.core.profile(id)?;
    let doing = if action.is_stop() {
        Doing::Stopping
    } else {
        // Server profiles run the server's VMM, not the local one.
        match &profile.location {
            Location::Local => shared.core.check_vmm()?,
            Location::Server(sid) => {
                if crate::servers::is_installing(sid) {
                    return Err(CommandError::new(Code::Busy));
                }
            }
        }
        shared.core.prepare_secrets();
        Doing::Starting
    };
    let busy = shared.machines.begin(id, doing)?;
    shared.machines.publish(app, &shared.core, &Scope::one(id));
    Ok((pid, busy))
}

/// Makes the action [`begin`] marked; the page hears how it went. The mark
/// goes once the outcome is said, or with a panic on the way.
fn carry_out(
    app: &AppHandle,
    shared: &Shared,
    id: &str,
    pid: &ProfileId,
    action: Action,
    busy: Busy,
) -> CommandResult<()> {
    let machines = shared.core.machines();
    // Whether the machine moved (a start of one already up did not).
    let started = |outcome: StartOutcome| {
        crate::harness_updates::after_start(app, pid, &outcome);
        matches!(outcome, StartOutcome::Started { .. })
    };
    let on_battery = shared.power.on_battery();
    let is_remote = shared
        .core
        .profiles
        .load(pid)
        .ok()
        .flatten()
        .is_some_and(|p| !p.location.is_local());
    let emit_step = |phase: &'static str| {
        if is_remote && matches!(action, Action::Start | Action::Restart) {
            crate::connect_progress::emit(app, id, phase);
        }
    };
    emit_step("connecting");
    if is_remote && matches!(action, Action::Start | Action::Restart) {
        emit_step("checking_part");
        if shared.core.runtime.can_start(pid).is_ok() {
            emit_step("starting");
        }
    }
    anclav_store_fs::clear_start_source(&shared.core.layout, pid);
    let result = match action {
        Action::Start => shared.core.start_machine(pid, on_battery).map(started),
        Action::Stop | Action::StopLowBattery(_) => machines.stop(pid).map(|()| true),
        Action::Restart => shared.core.restart_machine(pid, on_battery).map(started),
    };
    if result.is_ok() {
        emit_step("ready");
    }
    // Before `end`: the next read of the machine must find it said already.
    let did = match (&result, action) {
        (Ok(false), _) => None,
        (Err(_), a) if a.is_stop() => None,
        (Ok(true), Action::Start) => Some(PersonDid::Started),
        (Ok(true), Action::Stop) => Some(PersonDid::Stopped),
        (Ok(true), Action::StopLowBattery(percent)) => Some(PersonDid::AutoStoppedLowBattery(percent)),
        (Ok(true), Action::Restart) => Some(PersonDid::Restarted),
        (Err(e), _) => Some(PersonDid::StartFailed(e.to_string())),
    };
    if let Some(did) = did {
        crate::events::person(app, &shared.core, pid, did);
    }
    match (&result, action) {
        (Ok(_), Action::StopLowBattery(percent)) => shared.machines.set_auto_stopped(
            id,
            views::AutoStop {
                reason: views::StopReason::LowBattery,
                battery_percent: Some(percent),
            },
        ),
        (_, Action::Start | Action::Restart) | (Ok(_), Action::Stop) => {
            shared.machines.clear_auto_stopped(id);
        }
        (Err(_), Action::Stop | Action::StopLowBattery(_)) => {}
    }
    anclav_store_fs::clear_start_source(&shared.core.layout, pid);
    drop(busy);
    if (result.is_ok() && action.is_stop()) || action == Action::Restart {
        shared.computer_tools.clear_profile_session_grants(pid.as_str());
    }
    if result.is_ok() {
        crate::servers_autostart::after_machine_action(app, &shared.core, pid, action.is_stop());
        if !action.is_stop() {
            crate::reach::refresh(app, pid);
        }
    }
    let result = result.map(|_| ()).map_err(CommandError::from);
    if !action.is_stop() {
        note_start_telemetry(app, &shared.core, pid, &result);
    }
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
    if result.is_ok() && action.is_stop() {
        shared.pressure.invalidate();
    }
    result
}

fn note_start_telemetry(app: &AppHandle, core: &Core, pid: &ProfileId, result: &CommandResult<()>) {
    match result {
        Ok(()) => {
            crate::telemetry::note_milestone(core, "vm_booted_ok");
            if core
                .profiles
                .load(pid)
                .ok()
                .flatten()
                .is_some_and(|p| !matches!(p.exit, PublicExit::None))
            {
                crate::telemetry::note_milestone(core, "exit_connected");
            }
            crate::telemetry::trigger_initial_heartbeat_if_needed(app, core);
        }
        Err(error) => {
            crate::telemetry::note_first_run_error(core, crate::telemetry::classify_boot_error(error));
        }
    }
}

/// Starts a profile machine in the background without blocking the caller.
pub(crate) fn start_background(app: &AppHandle, shared: &Shared, id: String) -> CommandResult<()> {
    run(app, shared, id, Action::Start)
}

/// Restarts a profile machine in the background without blocking the caller;
/// the page sees it starting, and an error only when the restart fails, after
/// which `failed` runs (on the worker thread).
pub(crate) fn restart_background_then(
    app: &AppHandle,
    shared: &Shared,
    id: String,
    failed: impl FnOnce(&AppHandle, &Shared) + Send + 'static,
) -> CommandResult<()> {
    let (pid, busy) = begin(app, shared, &id, Action::Restart)?;
    let worker = app.clone();
    std::thread::spawn(move || {
        let shared = worker.state::<Shared>();
        if carry_out(&worker, &shared, &id, &pid, Action::Restart, busy).is_err() {
            failed(&worker, &shared);
        }
    });
    Ok(())
}

/// Stops a profile machine in the background because host battery is low.
pub(crate) fn stop_for_low_battery(
    app: &AppHandle,
    shared: &Shared,
    id: String,
    percent: u8,
) -> CommandResult<()> {
    run(app, shared, id, Action::StopLowBattery(percent))
}

/// Populates `stop_reason`, `stop_battery_percent`, and `stopped_idle` on `summary`.
pub(super) fn apply_stop_reason(
    cache: &Mutex<HashMap<String, Option<views::AutoStop>>>,
    core: &Core,
    id: &ProfileId,
    summary: &mut ProfileSummary,
) {
    let key = id.as_str();
    if summary.state != views::ProfileState::Stopped {
        if summary.state == views::ProfileState::Running {
            locked(cache).insert(key.to_owned(), None);
        }
        summary.stop_reason = None;
        summary.stop_battery_percent = None;
        summary.stopped_idle = false;
        return;
    }
    if summary.stopped_idle {
        summary.stop_reason = Some(views::StopReason::Idle);
        summary.stop_battery_percent = None;
        return;
    }
    let cached = locked(cache).get(key).copied();
    let resolved = if let Some(entry) = cached {
        entry
    } else if let Ok(events) = core.events.list(id, 16) {
        let from_log = views::auto_stop_from_events(&events);
        *locked(cache).entry(key.to_owned()).or_insert(from_log)
    } else {
        None
    };
    if let Some(auto) = resolved {
        summary.stop_reason = Some(auto.reason);
        summary.stop_battery_percent = auto.battery_percent;
        summary.stopped_idle = auto.reason == views::StopReason::Idle;
    }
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
        shared.machines.server_sweep.note(std::time::Instant::now());
        shared.machines.refresh_server_ids(app, server_ids);
        Ok(list)
    })
    .await
}
