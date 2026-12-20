//! Emergency "Panic Lock All" Tauri command: closes local profile browser and
//! terminal windows, stops all running local VMs, detaches every mounted local
//! encrypted container, clears in-memory vault caches, and refreshes the UI.

use anclav_app::{PersonDid, ProfileStore, panic_lock_local};
use serde::Serialize;
use tauri::Manager;
use crate::AppHandle;

use crate::error::CommandResult;
use crate::off_main;
use crate::profile_rows::Scope;

/// Structured outcome returned to the tray window and Settings UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanicLockResult {
    pub stopped_machines: usize,
    pub locked_containers: usize,
    pub errors: Vec<String>,
}

/// Stops all running local VMs, closes their browser and terminal windows,
/// detaches all mounted local encrypted containers, and wipes in-memory vault
/// master/staged key caches.
#[tauri::command]
pub async fn panic_lock_all(app: AppHandle) -> CommandResult<PanicLockResult> {
    off_main::run(app, |app, shared| {
        // Wipe cached master and staged-transfer keys, pending cookie sessions,
        // pending WireGuard/SSH private keys, and any ephemeral secret still on
        // the clipboard immediately and unconditionally before stopping VMs or
        // detaching containers.
        shared.core.vault.clear_memory_caches();
        shared.pending_cookies.clear_all();
        shared.pending_server_wg.clear_all();
        crate::ssh_key_picks::clear_all();
        crate::clipboard::clear_ephemeral_now(app);

        if let Ok(profiles) = shared.core.profiles.list() {
            for profile in profiles.iter().filter(|p| p.location.is_local()) {
                let id = profile.id.as_str();
                shared.terminals.close_owned(id);
                shared
                    .views
                    .close_owned(&crate::browser::view_owner(crate::window::MAIN, id));
                shared.browsers.set_embedded(id, false);
                // Locked, its browser ends: its window does not dock back.
                crate::browser_window::end_standalone(app, id);
                if let Some(window) = app.get_webview_window(&crate::terminal_window::label(id)) {
                    let _ = window.close();
                }
            }
        }

        let outcome = panic_lock_local(
            &shared.core.profiles,
            shared.core.runtime.local(),
            shared.core.local_crypt.as_ref(),
        )?;

        for pid in &outcome.stopped_ids {
            shared.machines.clear_auto_stopped(pid.as_str());
            crate::events::person(app, &shared.core, pid, PersonDid::Stopped);
        }

        shared.machines.publish(app, &shared.core, &Scope::All);

        Ok(PanicLockResult {
            stopped_machines: outcome.stopped_machines,
            locked_containers: outcome.locked_containers,
            errors: outcome.errors,
        })
    })
    .await
}
