//! Profile creation, device drawing, and module toggling (`persona`, `agents`).

use anclav_app::{LocalCrypt, MachineDisks, MachineRuntime, NewProfileOptions, ProfileStore, SshKeys};
use anclav_domain::{
    Device, Exit, FolderId, Location, Profile, ServerId, ServerMode, TorConfig, UserName, WireGuard,
};
use rand::rng;
use serde::Serialize;
use crate::AppHandle;

use crate::Shared;
use crate::core::Core;
use crate::error::{CommandError, CommandResult};
use crate::off_main;
use crate::profiles::{changed, detail};
use crate::views::{self, DeviceView, Hardware, ProfileDetail, ProfileSummary, ResourcesView, SizesView};

/// A device drawn for the «New profile» dialog: shown, not saved. The page sends
/// `device` back as it is to make the profile with it, and writes its line
/// («admin@debian-4f1c · Neoverse-N1 · 4 cores · 4 GB · UTC») from the rest.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawnDevice {
    pub device: Device,
    pub resources: ResourcesView,
    pub view: DeviceView,
    pub hardware: Hardware,
    pub sizes: SizesView,
    pub max_cores: u8,
    pub max_memory_mib: u32,
}

#[tauri::command]
pub async fn draw_device(app: AppHandle) -> CommandResult<DrawnDevice> {
    off_main::run(app, |_, shared| Ok(draw(shared))).await
}

fn draw(shared: &Shared) -> DrawnDevice {
    let svc = shared.core.profile_service();
    let device = svc.draw(&mut rng());
    let resources = svc.new_resources();
    let limits = svc.host_limits();
    DrawnDevice {
        view: views::device(&device),
        hardware: views::hardware(&device, &resources, true),
        resources: resources.into(),
        device,
        sizes: limits.sizes().into(),
        max_cores: limits.max_cores,
        max_memory_mib: limits.max_memory_mib,
    }
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "independent profile creation module and encryption flags"
)]
pub(crate) struct CreateProfileRequest {
    pub(crate) name: String,
    pub(crate) device: Device,
    pub(crate) resources: ResourcesView,
    pub(crate) exit: String,
    pub(crate) server: Option<String>,
    pub(crate) runtime_mode: Option<ServerMode>,
    pub(crate) folder: Option<String>,
    pub(crate) encrypted: bool,
    pub(crate) persona_enabled: bool,
    pub(crate) agents_enabled: bool,
    pub(crate) vault_enabled: bool,
}

#[cfg(test)]
pub(crate) fn create_profile_in_core(core: &Core, req: CreateProfileRequest) -> CommandResult<Profile> {
    create_profile_with_wg(core, req, None)
}

pub(crate) fn create_profile_with_wg(
    core: &Core,
    req: CreateProfileRequest,
    wireguard: Option<WireGuard>,
) -> CommandResult<Profile> {
    let folder_id = req
        .folder
        .as_deref()
        .map(|id| FolderId::try_from(id).map_err(|_| CommandError::new(crate::error::Code::FolderNotFound)))
        .transpose()?;
    let (location, runtime_mode, server_user) = match req.server {
        None => (Location::Local, ServerMode::MicroVm, None),
        Some(id) => {
            let sid = ServerId::try_from(id.as_str())
                .map_err(|_| CommandError::internal(format!("not a server id: {id}")))?;
            let (loc, mode) = core.servers().place_with_mode(&sid, req.runtime_mode)?;
            if mode.is_direct_host() && req.encrypted {
                return Err(CommandError::new(crate::error::Code::DirectHostUnsupported)
                    .with("feature", "disk encryption"));
            }
            let user = if mode.is_direct_host() {
                let server = core.servers().get(&sid)?;
                Some(UserName::direct_host_login(server.user.as_str()).map_err(|err| {
                    CommandError::new(crate::error::Code::DirectHostUser)
                        .with("name", server.name.as_str())
                        .with("user", server.user.as_str())
                        .detail(err)
                })?)
            } else {
                None
            };
            (loc, mode, user)
        }
    };
    if req.encrypted || wireguard.is_some() {
        core.prepare_secrets();
    }
    let mut device = req.device;
    if let Some(user) = server_user {
        device.user = user;
    }
    let encrypted = req.encrypted;
    let svc = core.profile_service();
    let options = NewProfileOptions {
        persona_enabled: req.persona_enabled,
        agents_enabled: req.agents_enabled,
        vault_enabled: req.vault_enabled,
        runtime_mode,
    };
    let profile = core.folders().with_verified_folder(folder_id.as_ref(), |fid| {
        let profile = match (encrypted, &location) {
            (true, Location::Local) => svc.create_local_encrypted_with_options(
                &req.name,
                device,
                req.resources.into(),
                fid,
                options,
                core.local_crypt.as_ref(),
            )?,
            (true, Location::Server(_)) => svc.create_encrypted_on_server_with_options(
                &req.name,
                device,
                req.resources.into(),
                location,
                fid,
                options,
                &core.servers,
            )?,
            (false, _) => svc.create_in_folder_with_options(
                &req.name,
                device,
                req.resources.into(),
                location,
                fid,
                options,
            )?,
        };
        let exit_result = if runtime_mode.is_direct_host() {
            Ok(profile.clone())
        } else if let Some(wg) = wireguard {
            svc.set_exit(&profile.id, &Exit::WireGuard(Box::new(wg)))
        } else if req.exit == "system" {
            svc.set_exit(&profile.id, &Exit::System)
        } else if req.exit == "tor" {
            svc.set_exit(&profile.id, &Exit::Tor(TorConfig::default()))
        } else {
            Ok(profile.clone())
        };
        match exit_result {
            Ok(updated) => Ok(updated),
            Err(err) => {
                rollback_created_profile(core, &profile);
                Err(err)
            }
        }
    })?;
    Ok(profile)
}

/// Best-effort rollback for a profile whose initial exit setup failed.
/// Tries full `delete_with_crypt` first, then falls back to direct local cleanup
/// so a locked/unavailable secret store never leaves an orphaned profile on disk.
fn rollback_created_profile(core: &Core, profile: &Profile) {
    let svc = core.profile_service();
    if svc
        .delete_with_crypt(
            &profile.id,
            &core.runtime,
            &core.disks,
            &core.keys,
            core.local_crypt.as_ref(),
            true,
        )
        .is_ok()
    {
        return;
    }
    if profile.location.is_local() && profile.encrypted {
        let _ = core.local_crypt.detach(&profile.id);
    }
    let _ = core.runtime.remove(&profile.id);
    let _ = core.disks.delete(&profile.id);
    let _ = core.keys.delete(&profile.id);
    let _ = core.profiles.delete(&profile.id);
}

/// `exit`: none or system; a proxy or a tunnel is set on the profile's page,
/// or via `wireguard_token` from `pick_server_wireguard`.
/// `server`: the server it lives on (one whose check passed); none: here.
/// `folder`: optional profile folder id to assign on creation.
/// `encrypted`: encrypt the profile's disk (AES-256 container locally, or `gocryptfs` on a server).
/// `persona_enabled`: opt in to the isolated device-identity module (off by default).
/// `agents_enabled`: enable the AI agents module (on by default).
/// `wireguard_token`: optional opaque token from `pick_server_wireguard` for a `.conf` exit.
#[expect(clippy::too_many_arguments, reason = "Tauri command parameters")]
#[tauri::command]
pub async fn create_profile(
    app: AppHandle,
    name: String,
    device: Device,
    resources: ResourcesView,
    exit: String,
    server: Option<String>,
    runtime_mode: Option<ServerMode>,
    folder: Option<String>,
    encrypted: Option<bool>,
    persona_enabled: Option<bool>,
    agents_enabled: Option<bool>,
    vault_enabled: Option<bool>,
    wireguard_token: Option<String>,
) -> CommandResult<ProfileSummary> {
    let req = CreateProfileRequest {
        name,
        device,
        resources,
        exit,
        server,
        runtime_mode,
        folder,
        encrypted: encrypted.unwrap_or(false),
        persona_enabled: persona_enabled.unwrap_or(false),
        agents_enabled: agents_enabled.unwrap_or(true),
        vault_enabled: vault_enabled.unwrap_or(false),
    };
    off_main::run(app, move |app, shared| {
        let (wg, restore) = match wireguard_token
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
        {
            Some(token) => {
                let Some((wg, restore)) = shared.pending_server_wg.take_restorable(token) else {
                    return Err(CommandError::new(crate::error::Code::WireGuard)
                        .with("problem", "choose the WireGuard configuration file again"));
                };
                (Some(wg), Some(restore))
            }
            None => (None, None),
        };
        let profile = match create_profile_with_wg(&shared.core, req, wg) {
            Ok(profile) => profile,
            Err(err) => {
                if let Some(restore) = restore {
                    shared.pending_server_wg.restore(restore);
                }
                return Err(err);
            }
        };
        crate::telemetry::note_milestone(&shared.core, "profile_created");
        changed(app, shared, &profile.id);
        Ok(detail(shared, &profile)?.summary)
    })
    .await
}

/// Turns the optional isolated device-identity module on or off; a running machine
/// applies the change on its next start.
#[tauri::command]
pub async fn set_persona_enabled(app: AppHandle, id: String, enabled: bool) -> CommandResult<ProfileDetail> {
    off_main::run(app, move |app, shared| {
        let pid = views::profile_id(&id)?;
        let profile = shared.core.profile_service().set_persona_enabled(&pid, enabled)?;
        changed(app, shared, &profile.id);
        detail(shared, &profile)
    })
    .await
}

/// Turns the AI agents module on or off without deleting saved keys or tools.
#[tauri::command]
pub async fn set_agents_enabled(app: AppHandle, id: String, enabled: bool) -> CommandResult<ProfileDetail> {
    off_main::run(app, move |app, shared| {
        let pid = views::profile_id(&id)?;
        let profile = shared.core.profile_service().set_agents_enabled(&pid, enabled)?;
        changed(app, shared, &profile.id);
        detail(shared, &profile)
    })
    .await
}

/// Turns the per-profile encrypted Vault module on or off immediately without restarting the VM.
#[tauri::command]
pub async fn set_vault_enabled(app: AppHandle, id: String, enabled: bool) -> CommandResult<ProfileDetail> {
    off_main::run(app, move |app, shared| {
        let pid = views::profile_id(&id)?;
        let profile = shared.core.profile_service().set_vault_enabled(&pid, enabled)?;
        changed(app, shared, &profile.id);
        detail(shared, &profile)
    })
    .await
}

#[cfg(test)]
#[path = "profile_create_tests.rs"]
mod tests;
