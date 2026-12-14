//! Settings → Machines: what a running machine nobody uses does. A change
//! reaches the running machines at once (their VMMs time it), and the stopped
//! ones at their next start.

use anclav_store_fs::IdleSettings;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::app_log;
use crate::error::CommandResult;
use crate::off_main;
use crate::settings::{AppSettingsView, view};

const SECONDS_PER_MINUTE: u32 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IdleView {
    /// It stops after `stop_minutes` without use.
    pub stop: bool,
    pub stop_minutes: u32,
    /// It gives its memory back after a few minutes without use.
    pub give_back_memory: bool,
}

pub fn idle_view(s: &IdleSettings) -> IdleView {
    IdleView {
        stop: s.stop,
        stop_minutes: s.stop_after_s / SECONDS_PER_MINUTE,
        give_back_memory: s.give_back_memory,
    }
}

#[tauri::command]
pub async fn set_idle(app: AppHandle, value: IdleView) -> CommandResult<AppSettingsView> {
    off_main::run(app, move |_, shared| {
        let core = &shared.core;
        let updated = core.settings.update(|s| {
            let minutes_were = s.idle.stop_after_s / SECONDS_PER_MINUTE;
            s.idle.stop = value.stop;
            s.idle.give_back_memory = value.give_back_memory;
            // A time the page cannot show in whole minutes stays until another is picked.
            if value.stop_minutes != minutes_were {
                s.idle.stop_after_s = value.stop_minutes.max(1) * SECONDS_PER_MINUTE;
            }
        })?;
        // Saved either way; a machine that missed it gets it at its next start.
        if let Err(e) = core.machines_with_idle(updated.idle.policy()).apply_idle() {
            let _ = app_log::append(&core.layout.app_log(), "set_idle", &e.to_string());
        }
        view(core)
    })
    .await
}
