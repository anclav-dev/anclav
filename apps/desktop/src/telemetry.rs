//! Privacy-first opt-in anonymous telemetry (Syncthing model, Layer A) and
//! user-reviewed redacted error report submission.
//!
//! Strictly OFF by default, suppressed whenever `DO_NOT_TRACK` or
//! `ANCLAV_NO_TELEMETRY` is truthy, and never includes PII, IPs, paths,
//! profile/server names, keys, or prompts.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anclav_app::{ImageCatalog, ProfileStore, ProxyStore};
#[cfg(test)]
use anclav_release::MAX_TELEMETRY_BODY_BYTES;
use anclav_release::post_telemetry_json;
#[cfg(test)]
use anclav_store_fs::Language;
use anclav_store_fs::{Settings, TelemetrySettings};
use tauri::Manager;
use crate::AppHandle;

#[path = "telemetry_collect.rs"]
mod collect;
#[path = "telemetry_model.rs"]
mod model;

pub(crate) use self::collect::classify_boot_error;
use self::collect::{detect_install_channel, telemetry_os};
#[cfg(test)]
use self::collect::detect_install_channel_with;
use self::model::{
    ErrorReportPayload, PayloadInput, build_payload, env_disabled_with, is_heartbeat_due, new_uuid_v4,
    now_unix, resolve_endpoint_with, validate_error_report_json,
};
pub use self::model::{ErrorReportPreview, TelemetryView};
#[cfg(test)]
use self::model::{PREVIEW_INSTALL_ID_PLACEHOLDER, session_minutes_bucket};
use crate::Shared;
use crate::core::Core;
use crate::error::{CommandError, CommandResult};
use crate::off_main;
use crate::telemetry_redact::{MAX_DETAIL_CHARS, redact_bounded};

/// Public HTTPS endpoint for opt-in daily anonymous heartbeats.
pub const TELEMETRY_PING_URL: &str = "https://telemetry.anclav.sh/v1/ping";
/// Public HTTPS endpoint for explicitly submitted redacted error reports.
pub const ERROR_REPORT_URL: &str = "https://telemetry.anclav.sh/v1/error-report";

const INITIAL_HEARTBEAT_DELAY: Duration = Duration::from_secs(15);
const HEARTBEAT_CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
const HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(10);
const ERROR_REPORT_TIMEOUT: Duration = Duration::from_secs(8);
static PROCESS_START: OnceLock<Instant> = OnceLock::new();
static PING_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

struct PingGuard;
impl Drop for PingGuard {
    fn drop(&mut self) {
        PING_IN_FLIGHT.store(false, Ordering::Release);
    }
}

/// Returns `true` when `DO_NOT_TRACK` or `ANCLAV_NO_TELEMETRY` is `"1"`, `"true"`, or `"yes"`.
pub fn env_disabled() -> bool {
    env_disabled_with(|k| std::env::var(k).ok())
}

fn endpoint_url(default_url: &str, suffix: &str) -> String {
    resolve_endpoint_with(default_url, suffix, |k| std::env::var(k).ok())
}

fn build_view(core: &Core) -> CommandResult<TelemetryView> {
    let (settings, profiles, env_off) = (core.settings()?, core.profiles.list()?, env_disabled());
    let proxies = core.proxies.list().unwrap_or_default();
    let has_image = core.images.current().ok().flatten().is_some();
    let payload = build_payload(PayloadInput {
        settings: &settings,
        profiles: &profiles,
        proxies: &proxies,
        has_image,
        install_channel: detect_install_channel(),
        env_off,
        uptime: PROCESS_START.get_or_init(Instant::now).elapsed(),
    });
    let preview_json = serde_json::to_string_pretty(&payload).map_err(CommandError::failed)?;
    let effective = settings.telemetry.enabled && !env_off;
    Ok(TelemetryView {
        enabled: effective,
        asked: settings.telemetry.asked,
        env_disabled: env_off,
        install_id: settings.telemetry.install_id.filter(|_| effective),
        endpoint: endpoint_url(TELEMETRY_PING_URL, "/v1/ping"),
        preview_json,
    })
}

fn apply_telemetry_choice(core: &Core, enabled: bool, asked: bool, env_off: bool) -> CommandResult<Settings> {
    Ok(core.settings.update(|s| {
        if enabled && !env_off {
            s.telemetry.enabled = true;
            s.telemetry.asked = true;
            s.telemetry.install_id.get_or_insert_with(new_uuid_v4);
        } else if !enabled {
            s.telemetry.enabled = false;
            s.telemetry.asked = asked;
            s.telemetry.install_id = None;
            s.telemetry.last_sent_unix = None;
        } else {
            s.telemetry.asked = asked;
        }
    })?)
}

fn update_telemetry_if_changed(core: &Core, mut apply: impl FnMut(&mut TelemetrySettings) -> bool) {
    let Ok(mut current) = core.settings() else {
        return;
    };
    if !apply(&mut current.telemetry) {
        return;
    }
    let _ = core.settings.update(|s| {
        let _ = apply(&mut s.telemetry);
    });
}

/// Fail-silent, zero-network helper recording an allowlisted connected editor.
pub(crate) fn note_connected_editor(core: &Core, app_id: &str) {
    update_telemetry_if_changed(core, |t| t.record_editor(app_id));
}

/// Fail-silent, zero-network helper recording an allowlisted onboarding milestone.
pub(crate) fn note_milestone(core: &Core, milestone: &str) {
    update_telemetry_if_changed(core, |t| t.record_milestone(milestone));
}

/// Fail-silent, zero-network helper recording an allowlisted first-run error class.
pub(crate) fn note_first_run_error(core: &Core, err_class: &str) {
    update_telemetry_if_changed(core, |t| t.record_first_run_error(err_class));
}

/// Fail-silent, zero-network helper marking host-tools MCP bridge usage.
pub(crate) fn note_host_tools_mcp_used(core: &Core) {
    update_telemetry_if_changed(core, TelemetrySettings::mark_host_tools_mcp_used);
}

fn rotate_install_id(core: &Core, env_off: bool) -> CommandResult<()> {
    if !env_off {
        core.settings.update(|s| {
            if s.telemetry.enabled {
                s.telemetry.install_id = Some(new_uuid_v4());
                s.telemetry.last_sent_unix = None;
            }
        })?;
    }
    Ok(())
}

/// Returns the current opt-in telemetry state and verbatim heartbeat preview.
#[tauri::command]
pub async fn telemetry_state(app: AppHandle) -> CommandResult<TelemetryView> {
    off_main::run(app, |_, shared| build_view(&shared.core)).await
}
/// Updates opt-in telemetry preference, rotating/wiping `install_id` accordingly.
#[tauri::command]
pub async fn set_telemetry(app: AppHandle, enabled: bool, asked: bool) -> CommandResult<TelemetryView> {
    off_main::run(app, move |app, shared| {
        let env_off = env_disabled();
        let updated = apply_telemetry_choice(&shared.core, enabled, asked, env_off)?;
        if updated.telemetry.enabled
            && !env_off
            && is_heartbeat_due(updated.telemetry.last_sent_unix, now_unix())
        {
            let handle = app.clone();
            let _ = std::thread::Builder::new()
                .name("telemetry-ping".into())
                .spawn(move || send_heartbeat_if_due(&handle));
        }
        build_view(&shared.core)
    })
    .await
}
/// Rotates the anonymous `UUIDv4` `install_id` when telemetry is enabled.
#[tauri::command]
pub async fn reset_telemetry_id(app: AppHandle) -> CommandResult<TelemetryView> {
    off_main::run(app, |_, shared| {
        rotate_install_id(&shared.core, env_disabled())?;
        build_view(&shared.core)
    })
    .await
}
/// Builds a redacted JSON error report preview for user review prior to sending.
#[tauri::command]
pub fn build_error_report(
    code: Option<String>,
    message: String,
    detail: Option<String>,
) -> CommandResult<ErrorReportPreview> {
    let payload = ErrorReportPayload {
        schema_version: 1,
        event: "error_report",
        app_version: env!("CARGO_PKG_VERSION"),
        os: telemetry_os(),
        arch: std::env::consts::ARCH,
        error_code: code.map(|c| redact_bounded(&c, 128)).filter(|c| !c.is_empty()),
        message: redact_bounded(&message, 1024),
        detail: detail
            .map(|d| redact_bounded(&d, MAX_DETAIL_CHARS))
            .filter(|d| !d.is_empty()),
    };
    let json = serde_json::to_string_pretty(&payload).map_err(CommandError::failed)?;
    Ok(ErrorReportPreview {
        json,
        endpoint: endpoint_url(ERROR_REPORT_URL, "/v1/error-report"),
    })
}
/// Sends a user-reviewed JSON error report to `ERROR_REPORT_URL` with an 8s timeout.
#[tauri::command]
pub async fn send_error_report(app: AppHandle, json: String) -> CommandResult<()> {
    validate_error_report_json(&json)?;
    off_main::run(app, move |_, _| {
        let ua = format!("anclav/{}", env!("CARGO_PKG_VERSION"));
        post_telemetry_json(
            &endpoint_url(ERROR_REPORT_URL, "/v1/error-report"),
            &json,
            &ua,
            ERROR_REPORT_TIMEOUT,
        )
        .map_err(CommandError::failed)
    })
    .await
}

/// Starts the non-blocking background thread that sends at most one opt-in heartbeat per 24h.
pub fn spawn_heartbeat_loop(app: AppHandle) {
    let _ = PROCESS_START.get_or_init(Instant::now);
    let _ = std::thread::Builder::new()
        .name("telemetry-heartbeat".into())
        .spawn(move || {
            std::thread::sleep(INITIAL_HEARTBEAT_DELAY);
            loop {
                send_heartbeat_if_due(&app);
                std::thread::sleep(HEARTBEAT_CHECK_INTERVAL);
            }
        });
}

fn send_heartbeat_if_due(app: &AppHandle) {
    if env_disabled()
        || PING_IN_FLIGHT
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
    {
        return;
    }
    let _guard = PingGuard;
    let shared = app.state::<Shared>();
    let Ok(settings) = shared.core.settings() else {
        return;
    };
    let now = now_unix();
    if !settings.telemetry.enabled
        || settings.telemetry.install_id.is_none()
        || !is_heartbeat_due(settings.telemetry.last_sent_unix, now)
    {
        return;
    }
    let profiles = shared.core.profiles.list().unwrap_or_default();
    let proxies = shared.core.proxies.list().unwrap_or_default();
    let has_image = shared.core.images.current().ok().flatten().is_some();
    let payload = build_payload(PayloadInput {
        settings: &settings,
        profiles: &profiles,
        proxies: &proxies,
        has_image,
        install_channel: detect_install_channel(),
        env_off: false,
        uptime: PROCESS_START.get_or_init(Instant::now).elapsed(),
    });
    let Ok(body) = serde_json::to_string_pretty(&payload) else {
        return;
    };
    let ua = format!("anclav/{}", env!("CARGO_PKG_VERSION"));
    if post_telemetry_json(
        &endpoint_url(TELEMETRY_PING_URL, "/v1/ping"),
        &body,
        &ua,
        HEARTBEAT_TIMEOUT,
    )
    .is_ok()
    {
        let _ = shared.core.settings.update(|s| {
            if s.telemetry.enabled {
                s.telemetry.last_sent_unix = Some(now);
            }
        });
    }
}

#[cfg(test)]
#[path = "telemetry_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "telemetry_fields_tests.rs"]
mod fields_tests;
