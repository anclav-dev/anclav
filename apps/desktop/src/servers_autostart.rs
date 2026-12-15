//! Desktop wiring for server reboot detection and automatic/manual machine
//! restart (ADR 0019, Phase 6): tracks wanted-running server profiles,
//! deduplicates concurrent reboot probes per server, runs auto-starts off-thread,
//! tracks manual-restart notices when `auto_start == false`, and refreshes the
//! profile list afterward.

#[path = "servers_autostart_state.rs"]
mod state;

use std::collections::{HashMap, HashSet};
use std::path::Path;

use anclav_app::{
    AutoStartOutcome, BootIdResult, ProfileAutoStart, ProfileStore, ServerAutoStartService,
    ServerAutoStartStore,
};
use anclav_domain::{Location, ProfileId, Server, ServerHealth, ServerId, parse_boot_id};
use tauri::{AppHandle, Emitter, Manager};

use crate::Shared;
use crate::core::Core;
use crate::error::{CommandError, CommandResult};
use crate::off_main;
use crate::profile_rows::Scope;
use crate::views::ProfileSummary;

use state::build_restart_views;
pub use state::{ServerAutoStarts, ServerRestartView};

/// Tauri event pushed whenever pending manual server restarts change.
pub const SERVER_RESTARTS_EVENT: &str = "server-restarts";

struct InFlightGuard {
    app: AppHandle,
    server: ServerId,
    active: bool,
}

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        if self.active {
            self.app.state::<Shared>().server_autostarts.abort(&self.server);
        }
    }
}

struct RefreshGuard<'a> {
    machines: &'a crate::machines::Machines,
    key: &'a str,
}

impl Drop for RefreshGuard<'_> {
    fn drop(&mut self) {
        self.machines.finish_server_refresh(self.key);
    }
}

struct ManualStartGuard<'a> {
    autostarts: &'a ServerAutoStarts,
    server: ServerId,
    active: bool,
}

impl Drop for ManualStartGuard<'_> {
    fn drop(&mut self) {
        if self.active {
            self.autostarts.abort_manual_start(&self.server);
        }
    }
}

fn parse_server_id(id: &str) -> CommandResult<ServerId> {
    ServerId::try_from(id).map_err(|_| CommandError::internal(format!("not a server id: {id}")))
}

fn log_start_failures(log: &Path, outcomes: &[ProfileAutoStart]) {
    for item in outcomes {
        if let AutoStartOutcome::Failed(reason) = &item.outcome {
            let _ = crate::app_log::append(log, "server-autostart", &format!("{}: {reason}", item.profile));
        }
    }
}

fn restart_views(shared: &Shared) -> Vec<ServerRestartView> {
    let pending = shared.server_autostarts.pending_manual_snapshot();
    if pending.is_empty() {
        return Vec::new();
    }
    let names: HashMap<ServerId, String> = shared
        .core
        .servers()
        .list()
        .unwrap_or_default()
        .into_iter()
        .map(|s| (s.id, s.name.to_string()))
        .collect();
    build_restart_views(pending, &names)
}

fn emit_restarts(app: &AppHandle, views: &[ServerRestartView]) {
    let _ = app.emit_to(crate::window::MAIN, SERVER_RESTARTS_EVENT, views);
}

fn publish_restarts(app: &AppHandle, shared: &Shared) {
    let views = restart_views(shared);
    emit_restarts(app, &views);
}

/// Returns servers that rebooted with `auto_start == false` while machines were running.
#[tauri::command]
pub async fn server_restarts(app: AppHandle) -> CommandResult<Vec<ServerRestartView>> {
    off_main::run(app, |_, shared| Ok(restart_views(shared))).await
}

/// Starts every pending wanted profile on `server_id`, prunes resolved profiles
/// from its manual-restart notice (retaining any that failed), refreshes all
/// profiles, and emits the updated notices list.
#[tauri::command]
pub async fn start_server_wanted(app: AppHandle, server_id: String) -> CommandResult<Vec<ServerRestartView>> {
    off_main::run(app, move |app, shared| {
        let sid = parse_server_id(&server_id)?;
        let Some(wanted) = shared.server_autostarts.begin_manual_start(&sid) else {
            return Ok(restart_views(shared));
        };
        let mut guard = ManualStartGuard {
            autostarts: &shared.server_autostarts,
            server: sid.clone(),
            active: true,
        };
        shared.core.prepare_secrets();
        let settings = shared.core.settings.load().unwrap_or_default();
        let machines = shared.core.machines_with_idle(settings.idle.policy_for(false));
        let tunnel = shared.core.entry_tunnel();
        let svc = ServerAutoStartService::new(&shared.core.server_autostart);
        let outcomes = svc.start_wanted(&sid, &wanted, &machines, &settings.default_entry, &tunnel);
        log_start_failures(&shared.core.layout.app_log(), &outcomes);
        let mut resolved = Vec::new();
        let mut failed = Vec::new();
        for item in outcomes {
            match item.outcome {
                AutoStartOutcome::Started | AutoStartOutcome::AlreadyRunning | AutoStartOutcome::Skipped => {
                    resolved.push(item.profile);
                }
                AutoStartOutcome::Failed(reason) => {
                    failed.push(format!("{}: {reason}", item.profile));
                }
            }
        }
        shared.server_autostarts.finish_manual_start(&sid, &resolved);
        guard.active = false;
        shared.machines.publish(app, &shared.core, &Scope::All);
        let views = restart_views(shared);
        emit_restarts(app, &views);
        if !failed.is_empty() {
            return Err(CommandError::failed(failed.join("; ")));
        }
        Ok(views)
    })
    .await
}

/// Dismisses the pending manual-restart notice for `server_id` and emits the
/// updated notices list.
#[tauri::command]
pub async fn dismiss_server_restart(
    app: AppHandle,
    server_id: String,
) -> CommandResult<Vec<ServerRestartView>> {
    off_main::run(app, move |app, shared| {
        let sid = parse_server_id(&server_id)?;
        let changed = shared.server_autostarts.dismiss_manual(&sid);
        let views = restart_views(shared);
        if changed {
            emit_restarts(app, &views);
        }
        Ok(views)
    })
    .await
}

/// Updates `wanted_running` after a successful start, restart, or stop of a
/// server profile, prunes it from any pending manual-restart banner, and
/// inspects any `boot_id` observed during the operation.
pub fn after_machine_action(app: &AppHandle, core: &Core, id: &ProfileId, stopped: bool) {
    if let Ok(Some(profile)) = core.profiles.load(id)
        && let Location::Server(sid) = &profile.location
    {
        if stopped {
            let _ = core.server_autostart.mark_stopped(sid, id);
        } else {
            let _ = core.server_autostart.mark_running(sid, id);
        }
        let shared = app.state::<Shared>();
        if shared.server_autostarts.prune_profile(id) {
            publish_restarts(app, &shared);
        }
        check_observed_boot_ids(app, core);
    }
}

/// Prunes a deleted profile from any pending manual-restart notice.
pub fn forget_profile(app: &AppHandle, id: &ProfileId) {
    let shared = app.state::<Shared>();
    if shared.server_autostarts.prune_profile(id) {
        publish_restarts(app, &shared);
    }
}

/// Forgets any profile that disappeared between two published profile lists.
pub fn prune_removed(app: &AppHandle, core: &Core, before: &[ProfileSummary], now: &[ProfileSummary]) {
    if before.is_empty() {
        return;
    }
    let kept: HashSet<&str> = now.iter().map(|p| p.id.as_str()).collect();
    let shared = app.state::<Shared>();
    let mut manual_changed = false;
    for old in before {
        if !kept.contains(old.id.as_str())
            && let Ok(pid) = ProfileId::try_from(old.id.as_str())
        {
            let _ = core.server_autostart.forget_profile(&pid);
            manual_changed |= shared.server_autostarts.prune_profile(&pid);
        }
    }
    if manual_changed {
        publish_restarts(app, &shared);
    }
}

/// Clears persisted and in-memory auto-start state for a removed server.
pub fn forget_server(app: &AppHandle, shared: &Shared, server: &ServerId) {
    let manual_changed = shared.server_autostarts.forget(server);
    shared.core.runtime.server().forget_boot_id(server);
    let _ = shared.core.server_autostart.forget_server(server);
    if manual_changed {
        publish_restarts(app, shared);
    }
}

/// Inspects a live-probed server's checked facts for a `boot_id` and schedules
/// reboot handling off-thread when it changed.
pub fn observe_server(app: &AppHandle, server: &Server) {
    if let ServerHealth::Checked { facts } = &server.health
        && let Some(boot_id) = &facts.boot_id
    {
        observe_boot_id(app, &server.id, boot_id);
    }
}

/// Inspects every `boot_id` observed by `RemoteMachines` helper reports.
pub fn check_observed_boot_ids(app: &AppHandle, core: &Core) {
    for (server_id, boot_id) in core.runtime.server().seen_boot_ids() {
        observe_boot_id(app, &server_id, &boot_id);
    }
}

/// Schedules deduplicated background reboot detection + auto-start for `server_id`.
pub fn observe_boot_id(app: &AppHandle, server_id: &ServerId, boot_id: &str) {
    let Some(clean) = parse_boot_id(boot_id) else {
        return;
    };
    let shared = app.state::<Shared>();
    if !shared.server_autostarts.try_start(server_id, &clean) {
        return;
    }
    let worker = app.clone();
    let sid = server_id.clone();
    let spawned = std::thread::Builder::new()
        .name("server-autostart".into())
        .spawn(move || run_worker(worker, sid, clean));
    if spawned.is_err() {
        shared.server_autostarts.abort(server_id);
    }
}

fn run_worker(app: AppHandle, sid: ServerId, mut boot_id: String) {
    let mut guard = InFlightGuard {
        app: app.clone(),
        server: sid.clone(),
        active: true,
    };
    let shared = app.state::<Shared>();
    shared.core.prepare_secrets();
    loop {
        let Ok(server) = shared.core.servers().get(&sid) else {
            return;
        };
        let settings = shared.core.settings.load().unwrap_or_default();
        let machines = shared.core.machines_with_idle(settings.idle.policy_for(false));
        let tunnel = shared.core.entry_tunnel();
        let svc = ServerAutoStartService::new(&shared.core.server_autostart);
        let handled = match svc.handle_boot_id(&server, &boot_id, &machines, &settings.default_entry, &tunnel)
        {
            Ok(BootIdResult::NoAction) => Some(boot_id),
            Ok(BootIdResult::AutoStarted(outcomes)) => {
                log_start_failures(&shared.core.layout.app_log(), &outcomes);
                if shared.server_autostarts.dismiss_manual(&sid) {
                    publish_restarts(&app, &shared);
                }
                if !outcomes.is_empty() {
                    shared.machines.publish(&app, &shared.core, &Scope::All);
                }
                Some(boot_id)
            }
            Ok(BootIdResult::ManualRestartNeeded { wanted }) => {
                if shared.server_autostarts.set_manual(&sid, wanted) {
                    publish_restarts(&app, &shared);
                }
                Some(boot_id)
            }
            Err(e) => {
                let _ = crate::app_log::append(
                    &shared.core.layout.app_log(),
                    "server-autostart",
                    &format!("{sid}: {e}"),
                );
                None
            }
        };
        let Some(next_boot) = shared.server_autostarts.complete_step(&sid, handled) else {
            guard.active = false;
            return;
        };
        boot_id = next_boot;
    }
}

/// Refreshes one server profile's live status off-thread, checks observed boot
/// ids for reboots, clears its in-flight refresh mark, and publishes its row.
pub fn refresh_server_profile(app: &AppHandle, pid: &ProfileId, key: &str) {
    let shared = app.state::<Shared>();
    {
        let _guard = RefreshGuard {
            machines: &shared.machines,
            key,
        };
        shared.core.prepare_secrets();
        if matches!(
            shared.core.machines().status(pid),
            Ok(anclav_app::RuntimeStatus::Running { .. })
        ) && shared.server_autostarts.prune_profile(pid)
        {
            publish_restarts(app, &shared);
        }
        check_observed_boot_ids(app, &shared.core);
    }
    shared.machines.publish(app, &shared.core, &Scope::one(key));
}

/// Refreshes status for every known server profile off-thread so periodic ticks
/// observe new `MachineReport.boot_id` values after a server reboot.
pub fn poll_server_profiles(app: &AppHandle, shared: &Shared) {
    let server_ids = match shared.machines.cached_list() {
        Some((_, ids)) => ids,
        None => shared
            .core
            .profiles
            .list()
            .unwrap_or_default()
            .into_iter()
            .filter(|p| !p.location.is_local())
            .map(|p| p.id)
            .collect(),
    };
    if !server_ids.is_empty() {
        shared.machines.refresh_server_ids(app, server_ids);
    }
}
