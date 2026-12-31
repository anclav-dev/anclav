//! Profile commands: list, show, make (with a device drawn and shown first), change
//! the device or the exit, new identifiers, delete. Each is a thin call into the
//! same use cases the command line runs.

use crate::AppHandle;
use anclav_app::{ActivityLog, AppError, ExitFor, HostBuildTrustStore, RuntimeStatus, ServerAutoStartStore};
use anclav_domain::{Exit, Location, Profile, ProfileColor, ProfileIcon, ProfileId, ProxyKind};
use anclav_runtime_krun::HostMarkers;
use rand::rng;

use crate::core::Core;
pub use crate::device_views::{DeviceChange, apply};
use crate::error::{Code, CommandError, CommandResult};
use crate::exits::{ExitInput, exit_from_core};
use crate::profile_library_exit::set_library_exit;
use crate::profile_rows::Scope;
use crate::views::{self, CpuModelOption, ProfileDetail, ProfileSummary, ResourcesView};
use crate::{Shared, agent_ssh, dialogs, off_main};

pub(crate) fn detail(shared: &Shared, profile: &Profile) -> CommandResult<ProfileDetail> {
    if matches!(profile.location, Location::Server(_)) {
        shared.core.prepare_secrets();
    }
    let snap = crate::profile_rows::DetailSnapshot::load(&shared.core, profile)?;
    detail_from_snapshot(shared, profile, snap)
}

fn detail_from_snapshot(
    shared: &Shared,
    profile: &Profile,
    snap: crate::profile_rows::DetailSnapshot,
) -> CommandResult<ProfileDetail> {
    let core = &shared.core;
    let doing = shared.machines.doing(profile.id.as_str());
    let mut summary = views::summary_with(
        profile,
        &snap.status,
        doing,
        snap.saved_proxy.as_ref(),
        snap.image_older,
        snap.browser_cap,
    );
    summary.server_name = profile
        .location
        .server()
        .and_then(|sid| core.servers().get(sid).ok())
        .map(|s| s.name.to_string());
    summary.last_used = core.logs.activity(&profile.id).ok().and_then(|a| a.last_used);
    shared.machines.apply_stop_reason(core, &profile.id, &mut summary);
    Ok(ProfileDetail {
        summary,
        server_info: views::ServerProfileInfo::for_profile(core, profile),
        device: views::device(&profile.device),
        resources: profile.resources.into(),
        sizes: core.profile_service().sizes(profile)?.into(),
        exit_view: views::exit_for(&profile.exit, snap.saved_proxy.as_ref()),
        exit_pin: profile.exit_pin.clone(),
        ssh_alias: anclav_ssh::ssh_alias(&profile.id),
        ssh_config_enabled: agent_ssh::is_enabled(core),
        host_build_enabled: profile.host_build_mode.is_enabled(),
        host_build_mode: profile.host_build_mode,
        stale: snap.changed.any(),
        exit_changed: snap.changed.exit,
        outdated: matches!(snap.status, RuntimeStatus::Running { outdated: true, .. }),
        error: views::failure(&snap.status),
        check: shared.machines.check(profile.id.as_str()),
        privacy: crate::privacy::view(&profile.presets),
        names_host: Vec::new(),
        ports: crate::ports::views(profile, &snap.status),
        notes: profile.notes.clone(),
        cleanup_warnings: Vec::new(),
    })
}

/// After a change: the sidebar and the agent apps' ssh entries follow.
pub(crate) fn changed(app: &AppHandle, shared: &Shared, id: &ProfileId) {
    shared
        .machines
        .publish(app, &shared.core, &Scope::one(id.as_str()));
    agent_ssh::refresh(&shared.core);
}

#[tauri::command]
pub async fn get_profile(app: AppHandle, id: String) -> CommandResult<ProfileDetail> {
    off_main::run(app, move |app, shared| {
        let profile = shared.core.profile(&id)?;
        if profile.location.is_local() || shared.machines.doing(profile.id.as_str()).is_some() {
            return detail(shared, &profile);
        }
        let snap = crate::connect_progress::load_remote_snapshot(app, &shared.core, &profile)?;
        let shown = detail_from_snapshot(shared, &profile, snap)?;
        if shared.machines.doing(profile.id.as_str()).is_none() {
            crate::connect_progress::emit(app, profile.id.as_str(), "ready");
        }
        Ok(shown)
    })
    .await
}

#[tauri::command]
pub fn cpu_models() -> Vec<CpuModelOption> {
    views::cpu_models()
}

#[tauri::command]
pub fn device_choices() -> views::DeviceChoices {
    views::device_choices()
}

/// Another name for the profile; its id, machine and ssh entry stay.
#[tauri::command]
pub async fn rename_profile(app: AppHandle, id: String, name: String) -> CommandResult<ProfileDetail> {
    off_main::run(app, move |app, shared| {
        let id = views::profile_id(&id)?;
        let profile = shared.core.profile_service().rename(&id, &name)?;
        changed(app, shared, &profile.id);
        detail(shared, &profile)
    })
    .await
}

/// Sets or resets a profile's custom icon and tint colour.
#[tauri::command]
pub async fn set_profile_appearance(
    app: AppHandle,
    id: String,
    icon: Option<ProfileIcon>,
    color: Option<ProfileColor>,
) -> CommandResult<ProfileDetail> {
    off_main::run(app, move |app, shared| {
        let id = views::profile_id(&id)?;
        let profile = shared.core.profile_service().set_appearance(&id, icon, color)?;
        changed(app, shared, &profile.id);
        detail(shared, &profile)
    })
    .await
}

/// Updates a profile's free-form notes and lowercase tags.
#[tauri::command]
pub async fn set_profile_meta(
    app: AppHandle,
    id: String,
    notes: Option<String>,
    tags: Vec<String>,
) -> CommandResult<ProfileDetail> {
    off_main::run(app, move |app, shared| {
        let id = views::profile_id(&id)?;
        let profile = shared
            .core
            .profile_service()
            .set_notes_and_tags(&id, notes.as_deref(), &tags)?;
        changed(app, shared, &profile.id);
        detail(shared, &profile)
    })
    .await
}

/// Clones a stopped local profile (APFS `CoW` or fresh encrypted container) with a fresh identity;
/// the harnesses' other accounts only with `accounts` (ADR 0037).
#[tauri::command]
pub async fn clone_profile(
    app: AppHandle,
    id: String,
    name: Option<String>,
    accounts: bool,
) -> CommandResult<ProfileSummary> {
    off_main::run(app, move |app, shared| {
        let id = views::profile_id(&id)?;
        if shared.machines.doing(id.as_str()).is_some() {
            return Err(CommandError::new(Code::Busy));
        }
        let src = shared.core.profile_service().get(&id)?;
        if src.encrypted {
            shared.core.prepare_secrets();
        }
        let cloned = shared.core.profile_service().clone_with_accounts(
            &id,
            name.as_deref(),
            accounts,
            &shared.core.runtime,
            &shared.core.disks,
            shared.core.local_crypt.as_ref(),
        )?;
        changed(app, shared, &cloned.id);
        Ok(detail(shared, &cloned)?.summary)
    })
    .await
}

#[tauri::command]
pub async fn update_device(app: AppHandle, id: String, change: DeviceChange) -> CommandResult<ProfileDetail> {
    off_main::run(app, move |app, shared| {
        let profile = shared.core.profile(&id)?;
        let device = apply(change, profile.device.clone())?;
        let saved = shared
            .core
            .profile_service()
            .update_device(&profile.id, device, &HostMarkers)?;
        changed(app, shared, &saved.profile.id);
        let mut shown = detail(shared, &saved.profile)?;
        shown.names_host = saved.names_host.iter().map(views::finding).collect();
        Ok(shown)
    })
    .await
}

/// The machine's cores, memory and disk, all three.
#[tauri::command]
pub async fn update_resources(
    app: AppHandle,
    id: String,
    resources: ResourcesView,
) -> CommandResult<ProfileDetail> {
    off_main::run(app, move |app, shared| {
        let id = views::profile_id(&id)?;
        let profile = shared
            .core
            .profile_service()
            .update_resources(&id, resources.into())?;
        changed(app, shared, &profile.id);
        detail(shared, &profile)
    })
    .await
}

/// Converts an existing stopped local profile to AES-256 disk encryption in place.
#[tauri::command]
pub async fn encrypt_profile(app: AppHandle, id: String) -> CommandResult<ProfileDetail> {
    off_main::run(app, move |app, shared| {
        let id = views::profile_id(&id)?;
        if shared.machines.doing(id.as_str()).is_some() {
            return Err(CommandError::new(Code::Busy));
        }
        shared.core.prepare_secrets();
        let outcome = shared.core.profile_service().encrypt_local_profile(
            &id,
            &shared.core.runtime,
            &shared.core.disks,
            shared.core.local_crypt.as_ref(),
            &shared.core.snapshots,
        )?;
        for warning in &outcome.warnings {
            eprintln!("anclav: warning: {warning}");
        }
        changed(app, shared, &outcome.profile.id);
        let mut shown = detail(shared, &outcome.profile)?;
        shown.cleanup_warnings = outcome.warnings;
        Ok(shown)
    })
    .await
}

/// Another machine for whatever saw this one (`Device::renewed`), from its
/// next start.
#[tauri::command]
pub async fn new_device(app: AppHandle, id: String) -> CommandResult<ProfileDetail> {
    off_main::run(app, move |app, shared| {
        let profile = shared.core.profile(&id)?;
        let service = shared.core.profile_service();
        let device = service.renewed(&profile.device, &mut rng());
        let profile = service.update_device(&profile.id, device, &HostMarkers)?.profile;
        changed(app, shared, &profile.id);
        detail(shared, &profile)
    })
    .await
}

#[tauri::command]
pub async fn set_exit(app: AppHandle, id: String, exit: ExitInput) -> CommandResult<ProfileDetail> {
    off_main::run(app, move |app, shared| {
        shared.core.prepare_secrets();
        let jump_pick = exit.jump.as_ref().and_then(|j| j.private_key_token.clone());
        let picked_key = exit.private_key_token.clone();
        let svc = shared.core.profile_service();
        let profile = shared.core.profile(&id)?;
        // The saved exit with its secrets: an empty password field keeps the saved one.
        // Fall back to `Exit::None` if a referenced saved proxy is broken/missing so
        // the profile can always be switched to another exit.
        let saved = svc
            .exit_with(&profile, &shared.core.proxies)
            .unwrap_or(Exit::None);
        let exit_for = if profile.location.is_local() {
            ExitFor::ThisComputer
        } else {
            ExitFor::Server
        };
        let exit = exit_from_core(&shared.core, &exit, &saved, exit_for)?;
        let profile = match &exit {
            Exit::Http(p) => set_library_exit(&shared.core, &profile.id, ProxyKind::Http, p)?,
            Exit::Socks5(p) => set_library_exit(&shared.core, &profile.id, ProxyKind::Socks5, p)?,
            _ => svc.set_exit(&profile.id, &exit)?,
        };
        // The old exit's key line goes from its server; one out of reach keeps it.
        let _ = shared.core.servers().retire_exit_key(&saved, &exit);
        // A key picked from a file is kept in the exit now: drop the pick.
        for token in picked_key.iter().chain(jump_pick.iter()) {
            crate::ssh_key_picks::forget(token);
        }
        changed(app, shared, &profile.id);
        crate::events::exit_changed(app, &shared.core, &profile);
        crate::reach::refresh(app, &profile.id);
        detail(shared, &profile)
    })
    .await
}

/// Asks for a wg-quick `.conf` file and makes it the exit. `None`: the person
/// closed the panel. The keys go to the vault; the page sees the endpoint.
#[tauri::command]
pub async fn choose_wireguard(app: AppHandle, id: String) -> CommandResult<Option<ProfileDetail>> {
    let Some(path) = dialogs::pick_file(&app, "WireGuard configuration", &["conf"]).await else {
        return Ok(None);
    };
    off_main::run(app, move |app, shared| {
        let wg = crate::servers_wg::read_wireguard_conf_file(&path)?;
        shared.core.prepare_secrets();
        let profile = shared.core.profile(&id)?;
        let saved = crate::ssh_exit::snapshot_ssh_exit(&shared.core, &profile);
        let svc = shared.core.profile_service();
        let profile = svc.set_exit(&profile.id, &Exit::WireGuard(Box::new(wg)))?;
        let _ = shared.core.servers().retire_exit_key(&saved, &Exit::None);
        changed(app, shared, &profile.id);
        crate::events::exit_changed(app, &shared.core, &profile);
        crate::reach::refresh(app, &profile.id);
        detail(shared, &profile).map(Some)
    })
    .await
}

/// Deletes `id` and revokes its host-build trust approvals outside `profile_lock`.
fn delete_profile_in_core(core: &Core, id: &str) -> CommandResult<(ProfileId, CommandResult<()>)> {
    core.prepare_secrets();
    let profile = core.profile(id)?;
    let saved = crate::ssh_exit::snapshot_ssh_exit(core, &profile);
    core.profile_service()
        .delete_with_crypt(
            &profile.id,
            &core.runtime,
            &core.disks,
            &core.keys,
            core.local_crypt.as_ref(),
            false,
        )
        .map_err(|e| not_deleted(&profile, e))?;
    let _ = core.servers().retire_exit_key(&saved, &Exit::None);
    core.events.forget(&profile.id);
    let _ = core.server_autostart.forget_profile(&profile.id);
    crate::computer_tools::forget_profile_permissions(core, &profile.id);
    let _ = crate::terminal_script::Files::new(&core.layout.terminal_scripts(), profile.id.as_str()).remove();
    let trust_result = core
        .host_build_trust
        .lock()
        .and_then(|_| core.host_build_trust.revoke_profile(&profile.id))
        .map_err(Into::into);
    Ok((profile.id, trust_result))
}

/// A server profile its server could not delete says how to forget it here when gone; other errors stay as-is.
fn not_deleted(profile: &Profile, e: AppError) -> CommandError {
    if profile.location.is_local()
        || matches!(
            e,
            AppError::Running(_) | AppError::Unsynced(..) | AppError::Store(_) | AppError::NotFound(_)
        )
    {
        return e.into();
    }
    CommandError::new(Code::ServerProfileNotDeleted)
        .with("id", profile.id.as_str())
        .detail(e)
}

#[tauri::command]
pub async fn delete_profile(app: AppHandle, id: String) -> CommandResult<()> {
    off_main::run(app, move |app, shared| {
        let (profile_id, trust_result) = delete_profile_in_core(&shared.core, &id)?;
        shared.machines.forget_auto_stopped(profile_id.as_str());
        shared
            .computer_tools
            .clear_profile_session_grants(profile_id.as_str());
        crate::servers_autostart::forget_profile(app, &profile_id);
        changed(app, shared, &profile_id);
        trust_result
    })
    .await
}

#[cfg(test)]
#[path = "profiles_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "profiles_exit_tests.rs"]
mod exit_tests;
