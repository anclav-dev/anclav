//! Windows-side project folder lifecycle and graceful local-profile stop helpers.

use std::path::Path;
use std::sync::{Arc, PoisonError};
use std::time::Duration;

use anclav_win_bridge::{BridgeClient, ProjectDirty};
use anclav_win_host::{ProjectWatcher, WinShellError, map_picked_project_dir, wsl_to_windows};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};
use tokio::sync::mpsc;
use tokio::task::JoinSet;

use crate::win_app::os_ops::reject_windows_reparse;
use crate::win_app::{MAIN_WINDOW, WinAppState};

const HYDRATE_RPC_TIMEOUT: Duration = Duration::from_secs(5);
const QUIT_STOP_TIMEOUT: Duration = Duration::from_secs(15);

impl WinAppState {
    /// Rejects symlink/reparse ancestry and registers `(profile_id, project)` on
    /// `expected_watcher` off the Tokio worker thread iff it is still installed and
    /// unwatch epochs match.
    pub async fn watch_project_if_epoch(
        &self,
        expected_watcher: &Arc<ProjectWatcher>,
        profile_id: &str,
        project: &str,
        host_dir: &Path,
        expected_key_epoch: Option<u64>,
        expected_profile_epoch: u64,
    ) {
        let Some(current) = self.watcher() else {
            return;
        };
        if !Arc::ptr_eq(&current, expected_watcher) {
            return;
        }
        let watcher = Arc::clone(expected_watcher);
        let profile_id = profile_id.to_owned();
        let project = project.to_owned();
        let host_dir = host_dir.to_path_buf();
        let _ = tokio::task::spawn_blocking(move || {
            if reject_windows_reparse(&host_dir).is_ok() {
                let _ = watcher.watch_if_epoch(
                    profile_id,
                    project,
                    &host_dir,
                    expected_key_epoch,
                    expected_profile_epoch,
                );
            }
        })
        .await;
    }

    /// Stops watching `(profile_id, project)` off the Tokio worker thread.
    pub async fn unwatch_project(&self, profile_id: &str, project: &str) {
        let Some(watcher) = self.watcher() else {
            return;
        };
        let profile_id = profile_id.to_owned();
        let project = project.to_owned();
        let _ = tokio::task::spawn_blocking(move || watcher.unwatch(&profile_id, &project)).await;
    }

    /// Stops watching all projects belonging to `profile_id` off the Tokio worker thread.
    pub async fn unwatch_profile(&self, profile_id: &str) {
        let Some(watcher) = self.watcher() else {
            return;
        };
        let profile_id = profile_id.to_owned();
        let _ = tokio::task::spawn_blocking(move || watcher.unwatch_profile(&profile_id)).await;
    }
}

/// Installs a fresh `ProjectWatcher` backed by `client`'s dirty-notification channel,
/// returning any prior watcher so the caller can drop it outside locks and off Tokio workers.
pub(crate) fn install_project_watcher(
    state: &WinAppState,
    client: &Arc<BridgeClient>,
) -> Option<Arc<ProjectWatcher>> {
    let (dirty_tx, mut dirty_rx) = mpsc::channel::<ProjectDirty>(128);
    let dirty_client = Arc::clone(client);
    tauri::async_runtime::spawn(async move {
        while let Some(dirty) = dirty_rx.recv().await {
            let _ = dirty_client
                .notify_project_dirty(dirty.profile_id, dirty.project)
                .await;
        }
    });
    state
        .watcher
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .replace(Arc::new(ProjectWatcher::new(dirty_tx)))
}

/// Hydrates Windows 9p directory watchers for every existing profile's bound projects.
pub(crate) async fn hydrate_project_watchers(client: Arc<BridgeClient>, app: AppHandle) {
    let Ok(Ok(Value::Array(profiles))) = tokio::time::timeout(
        HYDRATE_RPC_TIMEOUT,
        client.call("list_profiles", json!({}), vec![]),
    )
    .await
    else {
        return;
    };
    let is_current = |st: &WinAppState| {
        st.shell
            .client()
            .is_some_and(|c| Arc::ptr_eq(&c, &client))
    };
    for profile in profiles {
        if !is_current(&app.state::<WinAppState>()) {
            return;
        }
        let Some(profile_id) = profile["id"].as_str() else {
            continue;
        };
        let Some((watcher, pre_snap)) = app
            .state::<WinAppState>()
            .watcher()
            .map(|w| {
                let snap = w.snapshot_profile_epochs(profile_id);
                (w, snap)
            })
        else {
            return;
        };
        let Ok(Ok(Value::Array(projects))) = tokio::time::timeout(
            HYDRATE_RPC_TIMEOUT,
            client.call("list_projects", json!({ "id": profile_id }), vec![]),
        )
        .await
        else {
            continue;
        };
        let state = app.state::<WinAppState>();
        for item in projects {
            if !is_current(&state) {
                return;
            }
            if let (Some(name), Some(host_path)) =
                (item["name"].as_str(), item["hostPath"].as_str())
                && let Ok(win_path) = wsl_to_windows(host_path)
            {
                state
                    .watch_project_if_epoch(
                        &watcher,
                        profile_id,
                        name,
                        Path::new(&win_path),
                        Some(pre_snap.key_epoch(name)),
                        pre_snap.profile_epoch(),
                    )
                    .await;
            }
        }
    }
}

/// Opens the native Windows folder picker, rejects symlink ancestry, translates the
/// path to `/mnt/<drive>/...`, and asks `anclav-daemon` to mint a one-time folder token.
/// Does NOT start watching until `add_project` commits the binding.
pub(crate) async fn pick_project_folder(
    app: &AppHandle,
    state: &WinAppState,
    id: &str,
) -> Result<Option<Value>, WinShellError> {
    let mut dialog = rfd::AsyncFileDialog::new().set_title("Choose project folder");
    if let Some(main_win) = app.get_webview_window(MAIN_WINDOW) {
        dialog = dialog.set_parent(&main_win);
    }
    let picked = dialog.pick_folder().await;
    let Some(folder) = picked else {
        return Ok(None);
    };
    let win_path = folder.path().to_string_lossy().into_owned();
    let wsl_path = map_picked_project_dir(&win_path)
        .map_err(|e| WinShellError::failed("invalid_path", e.to_string()))?;
    let folder_path = folder.path().to_path_buf();
    tokio::task::spawn_blocking(move || reject_windows_reparse(&folder_path))
        .await
        .map_err(|e| WinShellError::failed("reparse_check_failed", e.to_string()))??;
    let mut res = state
        .shell
        .daemon_call(
            "choose_host_dir".into(),
            json!({ "id": id, "path": &wsl_path }),
            vec![],
        )
        .await?;
    crate::win_app::commands::integrations::remap_folder_choice_to_windows(&mut res);
    Ok(Some(res))
}

/// Forwards `add_project` to `anclav-daemon` and starts Windows 9p directory watchers
/// for the bound project folders returned by the daemon.
pub(crate) async fn add_project_and_watch(
    state: &WinAppState,
    id: &str,
    folder: String,
    name: Option<String>,
    ignore: Vec<String>,
) -> Result<Value, WinShellError> {
    let pre_watch = state.watcher().map(|w| {
        let snap = w.snapshot_profile_epochs(id);
        (w, snap)
    });
    let res = state
        .shell
        .daemon_call(
            "add_project".into(),
            json!({
                "id": id,
                "folder": folder,
                "name": name,
                "ignore": ignore,
            }),
            vec![],
        )
        .await?;
    if let (Some(items), Some((watcher, pre_snap))) = (res.as_array(), pre_watch) {
        for item in items {
            if let (Some(proj_name), Some(host_path)) =
                (item["name"].as_str(), item["hostPath"].as_str())
                && let Ok(win_path) = wsl_to_windows(host_path)
            {
                state
                    .watch_project_if_epoch(
                        &watcher,
                        id,
                        proj_name,
                        Path::new(&win_path),
                        Some(pre_snap.key_epoch(proj_name)),
                        pre_snap.profile_epoch(),
                    )
                    .await;
            }
        }
    }
    Ok(res)
}

/// Forwards `remove_project` to `anclav-daemon` and stops the Windows watcher for `(id, name)`.
pub(crate) async fn remove_project_and_unwatch(
    state: &WinAppState,
    id: &str,
    name: &str,
) -> Result<Value, WinShellError> {
    let res = state
        .shell
        .daemon_call(
            "remove_project".into(),
            json!({ "id": id, "name": name }),
            vec![],
        )
        .await?;
    state.unwatch_project(id, name).await;
    Ok(res)
}

/// Forwards `delete_profile` to `anclav-daemon` and cleans up terminals, watchers, and port forwards.
pub(crate) async fn delete_profile_and_cleanup(
    state: &WinAppState,
    id: &str,
) -> Result<Value, WinShellError> {
    let res = state
        .shell
        .daemon_call("delete_profile".into(), json!({ "id": id }), vec![])
        .await?;
    state.terminals.clear_profile(id);
    state.close_forwards_for(id);
    state.shell.close_view(id);
    state.unwatch_profile(id).await;
    crate::win_app::ssh_config::sync_if_enabled(state).await;
    Ok(res)
}

/// Gracefully stops all running or starting local profiles on quit (never touching remote servers).
pub(crate) async fn stop_running_local_profiles(state: &WinAppState) {
    let Some(client) = state.shell.client() else {
        return;
    };
    let _ = tokio::time::timeout(QUIT_STOP_TIMEOUT, async {
        let Ok(Value::Array(profiles)) = client.call("list_profiles", json!({}), vec![]).await
        else {
            return;
        };
        let mut stops = JoinSet::new();
        for profile in profiles {
            let is_local = profile["location"].as_str() == Some("local");
            let active = matches!(profile["state"].as_str(), Some("running" | "starting"));
            if is_local
                && active
                && let Some(id) = profile["id"].as_str().map(str::to_owned)
            {
                let c = Arc::clone(&client);
                stops.spawn(async move {
                    let _ = c.call("stop_machine", json!({ "id": id }), vec![]).await;
                });
            }
        }
        while stops.join_next().await.is_some() {}
    })
    .await;
}
