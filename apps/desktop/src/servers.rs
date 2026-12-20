//! Settings → Servers (ADR 0019): the person's servers, each with its check's
//! result, its route and its auto start; thin calls into `ServersService`.

#[path = "server_views.rs"]
mod server_views;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};

use anclav_app::{InstallStep, KeyChoice, NewServer, ProfileStore, UpdateServer};
use anclav_domain::{Exit, ServerId};
use rand::rng;
use serde::{Deserialize, Serialize};
use tauri::Emitter;
use crate::AppHandle;

use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;
use crate::server_route::{Picked, picked_route};
use crate::servers_wg::RouteInput;

pub use server_views::{DiscoveredSshHostView, ServerView, command_error};
pub(crate) use server_views::{can_install_or_update, part_update, view, view_keyed};
use server_views::{discovered_view, view_keyed_with_profiles};

/// Where a server part's install is, for the page.
const INSTALL_EVENT: &str = "server-install";

/// Servers whose remote part is currently being installed or auto-updated.
static INSTALLING: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

/// RAII guard releasing a server's in-flight install lock on drop.
pub(crate) struct InstallGuard {
    id: String,
}

impl Drop for InstallGuard {
    fn drop(&mut self) {
        INSTALLING.lock().unwrap_or_else(PoisonError::into_inner).remove(&self.id);
    }
}

/// Acquires an exclusive in-flight server-part install lock for `id`,
/// returning `None` if an install or auto-update is already running for it.
pub(crate) fn try_lock_install(id: &ServerId) -> Option<InstallGuard> {
    let key = id.to_string();
    let inserted = INSTALLING.lock().unwrap_or_else(PoisonError::into_inner).insert(key.clone());
    inserted.then_some(InstallGuard { id: key })
}

/// Returns `true` while the remote part is being installed or auto-updated on `id`.
pub(crate) fn is_installing(id: &ServerId) -> bool {
    let key = id.to_string();
    INSTALLING.lock().unwrap_or_else(PoisonError::into_inner).contains(&key)
}

/// The remote parts' folder: WSL2 Windows-staged parts, packaged (`Resources`,
/// `AppImage` `../share/anclav`, `.deb` `../../share/anclav`), or dev `build/remote`.
pub(crate) fn parts_dir() -> Option<PathBuf> {
    crate::core::win_server_parts_dir()
        .filter(|d| d.join(anclav_remote::MANIFEST).is_file())
        .or_else(|| std::env::current_exe().ok().and_then(|e| parts_dir_from(&e)))
}

pub(crate) fn parts_dir_from(exe: &Path) -> Option<PathBuf> {
    let grand = exe.parent().and_then(Path::parent);
    let great = grand.and_then(Path::parent);
    [
        grand.map(|d| d.join("Resources/server-parts")),
        grand.map(|d| d.join("share/anclav/server-parts")),
        great.map(|d| d.join("share/anclav/server-parts")),
        cfg!(debug_assertions)
            .then(|| exe.ancestors().nth(3).map(|r| r.join("build/remote")))
            .flatten(),
    ]
    .into_iter()
    .flatten()
    .find(|d| d.join(anclav_remote::MANIFEST).is_file())
}

pub(crate) fn server_id(id: &str) -> CommandResult<ServerId> {
    ServerId::try_from(id).map_err(|_| CommandError::internal(format!("not a server id: {id}")))
}

#[tauri::command]
pub async fn list_servers(app: AppHandle) -> CommandResult<Vec<ServerView>> {
    off_main::run(app, |_, shared| {
        let core = &shared.core;
        let profiles = core.profiles.list().unwrap_or_default();
        Ok(core
            .servers()
            .list()?
            .iter()
            .map(|s| view_keyed_with_profiles(core, s, &profiles))
            .collect())
    })
    .await
}

/// Remote SSH hosts found in `~/.ssh/config` that are not yet added as servers.
#[tauri::command]
pub async fn discover_ssh_servers(app: AppHandle) -> CommandResult<Vec<DiscoveredSshHostView>> {
    off_main::run(app, |_, shared| {
        let discoverer = match crate::core::win_home_dir() {
            Some(home) => anclav_store_fs::FsSshConfigDiscoverer::new(home, vec![shared.core.layout.ssh_entries()]),
            None => anclav_store_fs::FsSshConfigDiscoverer::for_layout(&shared.core.layout),
        };
        Ok(shared
            .core
            .servers()
            .discover_ssh_hosts(&discoverer)?
            .into_iter()
            .map(discovered_view)
            .collect())
    })
    .await
}

/// Key pairs in `~/.ssh` (names only) for «Add server».
#[tauri::command]
pub async fn own_keys(app: AppHandle) -> CommandResult<Vec<String>> {
    off_main::run(app, |_, shared| {
        Ok(shared
            .core
            .servers()
            .own_keys()?
            .iter()
            .map(ToString::to_string)
            .collect())
    })
    .await
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewServerInput {
    #[serde(default)]
    pub name: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    /// A key pair's name in `~/.ssh`; none: a new key in the Keychain.
    pub own_key: Option<String>,
    /// How to reach it, before its first connection.
    pub route: RouteInput,
}

/// Keeps the server; the page checks it next, which adds the app's key there
/// when the server does not take it yet.
#[tauri::command]
pub async fn add_server(app: AppHandle, server: NewServerInput) -> CommandResult<ServerView> {
    off_main::run(app, move |_, shared| {
        shared.core.prepare_secrets();
        let (route, restore, via) = match picked_route(
            &shared.core,
            &server.route,
            &Exit::None,
            &shared.pending_server_wg,
        )? {
            Picked::Route(picked) => (picked.route, picked.restore, None),
            Picked::Via(via) => (Exit::System, None, Some(via)),
        };
        let new = NewServer {
            name: server.name,
            host: server.host,
            port: server.port,
            user: server.user,
            key: server.own_key.map_or(KeyChoice::Generate, KeyChoice::Own),
            route,
            via,
        };
        let result = shared.core.servers().add(new, &mut rng());
        if result.is_err()
            && let Some(entry) = restore
        {
            shared.pending_server_wg.restore(entry);
        }
        Ok(view(&result?))
    })
    .await
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum UpdateKeyInput {
    Keep,
    Own { name: String },
    Generate,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateServerInput {
    #[serde(default)]
    pub name: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub key: UpdateKeyInput,
}

/// Updates an existing server's name, endpoint, login user, or SSH key.
#[tauri::command]
pub async fn update_server(
    app: AppHandle,
    id: String,
    server: UpdateServerInput,
) -> CommandResult<ServerView> {
    off_main::run(app, move |app, shared| {
        shared.core.prepare_secrets();
        let sid = server_id(&id)?;
        let prev_name = shared.core.servers().get(&sid).ok().map(|s| s.name);
        let key = match server.key {
            UpdateKeyInput::Keep => None,
            UpdateKeyInput::Own { name } => Some(KeyChoice::Own(name)),
            UpdateKeyInput::Generate => Some(KeyChoice::Generate),
        };
        let update = UpdateServer {
            name: server.name,
            host: server.host,
            port: server.port,
            user: server.user,
            key,
        };
        let default_entry = shared.core.settings()?.default_entry;
        let updated = shared.core.servers().update(&sid, update, &default_entry)?;
        shared.core.relink_server(&sid);
        if prev_name.as_ref() != Some(&updated.name) {
            shared
                .machines
                .publish(app, &shared.core, &crate::profile_rows::Scope::All);
        }
        Ok(view_keyed(&shared.core, &updated))
    })
    .await
}

/// Checks the server with the app's key only. One that turns it away says
/// so in its health; the page then asks how to add the key
/// (`servers_key::add_server_key`), nothing else is tried on its own.
#[tauri::command]
pub async fn check_server(app: AppHandle, id: String) -> CommandResult<ServerView> {
    off_main::run(app, move |app, shared| {
        shared.core.prepare_secrets();
        let checked = shared.core.servers().check(&server_id(&id)?)?;
        crate::servers_autostart::observe_server(app, &checked);
        Ok(view_keyed(&shared.core, &checked))
    })
    .await
}

#[tauri::command]
pub async fn remove_server(app: AppHandle, id: String) -> CommandResult<()> {
    off_main::run(app, move |app, shared| {
        let sid = server_id(&id)?;
        let default_entry = shared.core.settings()?.default_entry;
        shared.core.servers().remove(&sid, &default_entry)?;
        shared.core.relink_server(&sid);
        crate::servers_autostart::forget_server(app, shared, &sid);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn set_server_auto_start(app: AppHandle, id: String, on: bool) -> CommandResult<ServerView> {
    off_main::run(app, move |_, shared| {
        let server = shared.core.servers().set_auto_start(&server_id(&id)?, on)?;
        Ok(view_keyed(&shared.core, &server))
    })
    .await
}

/// Another route, or another server to go through; an empty password field
/// keeps the kept one.
#[tauri::command]
pub async fn set_server_route(app: AppHandle, id: String, route: RouteInput) -> CommandResult<ServerView> {
    off_main::run(app, move |_, shared| {
        shared.core.prepare_secrets();
        let svc = shared.core.servers();
        let id = server_id(&id)?;
        let current = svc.route(&id).unwrap_or(Exit::None);
        let (route, restore) = match picked_route(&shared.core, &route, &current, &shared.pending_server_wg)?
        {
            Picked::Route(picked) => (picked.route, picked.restore),
            Picked::Via(via) => {
                let set = svc.set_via(&id, &via)?;
                shared.core.relink_server(&id);
                return Ok(view_keyed(&shared.core, &set));
            }
        };
        let result = svc.set_route(&id, &route);
        if result.is_ok() {
            shared.core.relink_server(&id);
        }
        if result.is_err()
            && let Some(entry) = restore
        {
            shared.pending_server_wg.restore(entry);
        }
        Ok(view_keyed(&shared.core, &result?))
    })
    .await
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct InstallEvent {
    id: String,
    /// checking, uploading, unpacking or installing.
    step: &'static str,
    sent: u64,
    total: u64,
}

/// Installs (or updates) the remote part; `server-install` events tell the
/// page where it is.
#[tauri::command]
pub async fn install_server(app: AppHandle, id: String) -> CommandResult<ServerView> {
    off_main::run(app, move |app, shared| {
        shared.core.prepare_secrets();
        let server = server_id(&id)?;
        let _install_lock = try_lock_install(&server).ok_or_else(|| CommandError::new(Code::Busy))?;
        let mut tell = |step: InstallStep| {
            let (step, sent, total) = match step {
                InstallStep::Checking => ("checking", 0, 0),
                InstallStep::Uploading { sent, total } => ("uploading", sent, total),
                InstallStep::Unpacking => ("unpacking", 0, 0),
                InstallStep::Installing => ("installing", 0, 0),
            };
            let event = InstallEvent {
                id: id.clone(),
                step,
                sent,
                total,
            };
            let _ = app.emit_to(crate::window::MAIN, INSTALL_EVENT, event);
        };
        let installed = shared
            .core
            .servers()
            .install(&server, &shared.core.parts, &mut tell)?;
        crate::servers_autostart::observe_server(app, &installed);
        Ok(view_keyed(&shared.core, &installed))
    })
    .await
}

/// Creates the dedicated `anclav` user on a `root` server, installs this
/// server's key for it, switches login to `anclav`, and checks the server.
#[tauri::command]
pub async fn setup_server_user(app: AppHandle, id: String) -> CommandResult<ServerView> {
    off_main::run(app, move |app, shared| {
        shared.core.prepare_secrets();
        let server = shared.core.servers().setup_dedicated_user(&server_id(&id)?)?;
        crate::servers_autostart::observe_server(app, &server);
        Ok(view_keyed(&shared.core, &server))
    })
    .await
}

/// Swap turned off: the server as checked again, and the swap partitions
/// whose old contents are still on its disk.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SwapOffView {
    pub server: ServerView,
    pub partitions: Vec<String>,
}

/// Turns swap off on the server now and after restarts (as root or with
/// `sudo -n`), then checks it; a login without either is told, nothing changes.
#[tauri::command]
pub async fn turn_off_server_swap(app: AppHandle, id: String) -> CommandResult<SwapOffView> {
    off_main::run(app, move |_, shared| {
        shared.core.prepare_secrets();
        let off = shared.core.servers().turn_off_swap(&server_id(&id)?)?;
        Ok(SwapOffView {
            server: view_keyed(&shared.core, &off.server),
            partitions: off.partitions,
        })
    })
    .await
}

/// Takes the remote part off the server; its profiles' folders stay.
#[tauri::command]
pub async fn uninstall_server(app: AppHandle, id: String) -> CommandResult<ServerView> {
    off_main::run(app, move |_, shared| {
        shared.core.prepare_secrets();
        let server = shared.core.servers().uninstall(&server_id(&id)?)?;
        Ok(view_keyed(&shared.core, &server))
    })
    .await
}
