//! Live connection and startup progress steps for remote server profiles (P1.4).
//!
//! Emitted to the main window on [`PROFILE_CONNECT_EVENT`] so opening or
//! starting a remote profile shows real stage labels instead of a silent grey
//! skeleton.

use anclav_app::AppError;
use anclav_domain::Profile;
use serde::Serialize;
use tauri::Emitter;
use crate::AppHandle;

use crate::core::Core;
use crate::error::CommandResult;
use crate::profile_rows::DetailSnapshot;

/// Tauri event name emitted for remote profile connection/startup milestones.
pub const PROFILE_CONNECT_EVENT: &str = "profile-connect-step";

/// One remote profile connection/startup progress milestone.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileConnectStep {
    pub profile_id: String,
    /// One of: `"connecting"`, `"checking_part"`, `"loading_status"`,
    /// `"starting"`, `"forwarding"`, `"ready"`.
    pub phase: &'static str,
}

/// Emits a connection/startup progress milestone to the main window.
pub fn emit(app: &AppHandle, profile_id: &str, phase: &'static str) {
    let _ = app.emit_to(
        crate::window::MAIN,
        PROFILE_CONNECT_EVENT,
        ProfileConnectStep {
            profile_id: profile_id.to_owned(),
            phase,
        },
    );
}

/// Loads a remote profile's status snapshot while emitting live progress phases.
pub(crate) fn load_remote_snapshot(
    app: &AppHandle,
    core: &Core,
    profile: &Profile,
) -> CommandResult<DetailSnapshot> {
    emit(app, profile.id.as_str(), "connecting");
    core.prepare_secrets();
    let status = core
        .runtime
        .status_for(profile)
        .map_err(|e| AppError::at("machine status", e))?;
    emit(app, profile.id.as_str(), "loading_status");
    DetailSnapshot::from_status(core, profile, status)
}
