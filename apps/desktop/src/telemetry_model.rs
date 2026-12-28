//! Pure data types, payload builders, and validators for `telemetry.rs`.

use std::collections::BTreeSet;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anclav_domain::{Profile, SavedProxy};
use anclav_release::MAX_TELEMETRY_BODY_BYTES;
use anclav_store_fs::{Language, Settings, TelemetrySettings};
use rand::RngCore;
use serde::Serialize;

use super::collect::{
    collect_connected_editors, collect_exit_modes, collect_feature_flags, collect_onboarding_milestones,
    resolve_first_run_error, telemetry_os,
};
use crate::error::{CommandError, CommandResult};

const HEARTBEAT_INTERVAL_SECS: u64 = 86_400;
pub(super) const INITIAL_EMPTY_DEFER: Duration = Duration::from_secs(5 * 60);
pub(super) const HEARTBEAT_CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
pub(super) const PREVIEW_INSTALL_ID_PLACEHOLDER: &str = "<generated-on-opt-in>";

/// Exact JSON payload sent on daily heartbeats and previewed verbatim in Settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TelemetryPayload {
    pub schema_version: u8,
    pub event: &'static str,
    pub install_id: String,
    pub app_version: &'static str,
    pub os: &'static str,
    pub arch: &'static str,
    pub locale: String,
    pub profile_count: usize,
    pub location_types: Vec<&'static str>,
    pub installed_harnesses: Vec<String>,
    pub browser_enabled_count: usize,
    pub session_minutes_bucket: &'static str,
    pub exit_modes: Vec<&'static str>,
    pub install_channel: &'static str,
    pub feature_flags: Vec<&'static str>,
    pub connected_editors: Vec<&'static str>,
    pub onboarding_milestones: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_run_error: Option<&'static str>,
}

/// Inputs required to assemble a `TelemetryPayload` deterministically.
#[derive(Debug, Clone, Copy)]
pub(super) struct PayloadInput<'a> {
    pub(super) settings: &'a Settings,
    pub(super) profiles: &'a [Profile],
    pub(super) proxies: &'a [SavedProxy],
    pub(super) has_image: bool,
    pub(super) install_channel: &'static str,
    pub(super) env_off: bool,
    pub(super) uptime: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct ErrorReportPayload {
    pub(super) schema_version: u8,
    pub(super) event: &'static str,
    pub(super) app_version: &'static str,
    pub(super) os: &'static str,
    pub(super) arch: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) error_code: Option<String>,
    pub(super) message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) detail: Option<String>,
}

/// Current telemetry state and verbatim JSON preview sent to the desktop UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TelemetryView {
    pub enabled: bool,
    pub asked: bool,
    pub env_disabled: bool,
    pub install_id: Option<String>,
    pub endpoint: String,
    pub preview_json: String,
}

/// Redacted error report preview shown before the user chooses to send it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorReportPreview {
    pub json: String,
    pub endpoint: String,
}

pub(super) fn env_disabled_with(env: impl Fn(&str) -> Option<String>) -> bool {
    ["DO_NOT_TRACK", "ANCLAV_NO_TELEMETRY"].into_iter().any(|k| {
        env(k).is_some_and(|v| {
            let t = v.trim();
            t == "1" || t.eq_ignore_ascii_case("true") || t.eq_ignore_ascii_case("yes")
        })
    })
}

pub(super) fn new_uuid_v4() -> String {
    let mut b = [0u8; 16];
    rand::rng().fill_bytes(&mut b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    )
}

pub(super) fn resolve_endpoint_with(
    default_url: &str,
    suffix: &str,
    env: impl Fn(&str) -> Option<String>,
) -> String {
    let Some(raw) = env("ANCLAV_TELEMETRY_ENDPOINT") else {
        return default_url.to_owned();
    };
    let s = raw.trim().trim_end_matches('/');
    let bad = s.is_empty()
        || s.bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace() || b == b'\\' || b == b'@');
    let ok = !bad
        && (s.strip_prefix("https://").is_some_and(|r| !r.is_empty())
            || (cfg!(test) && s.strip_prefix("http://127.0.0.1:").is_some_and(|r| !r.is_empty())));
    if !ok {
        return default_url.to_owned();
    }
    let base = s
        .strip_suffix("/v1/ping")
        .or_else(|| s.strip_suffix("/v1/error-report"))
        .unwrap_or(s);
    format!("{base}{suffix}")
}

pub(super) fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub(super) const fn is_heartbeat_due(last_sent_unix: Option<u64>, now: u64) -> bool {
    match last_sent_unix {
        None => true,
        Some(prev) => now.saturating_sub(prev) >= HEARTBEAT_INTERVAL_SECS,
    }
}

/// Defers the very first heartbeat when the user has opted in before creating
/// any profile so onboarding does not burn the 24h cooldown on an empty ping.
pub(super) fn should_defer_empty_initial_ping(
    settings: &TelemetrySettings,
    profile_count: usize,
    uptime: Duration,
) -> bool {
    settings.last_sent_unix.is_none() && profile_count == 0 && uptime < INITIAL_EMPTY_DEFER
}

/// Returns the background heartbeat loop's next sleep interval.
/// While an opted-in user has not yet sent an initial heartbeat, checks again
/// after the remaining `INITIAL_EMPTY_DEFER` window instead of waiting 6 hours.
pub(super) fn next_heartbeat_sleep(
    settings: &TelemetrySettings,
    profile_count: usize,
    uptime: Duration,
) -> Duration {
    if settings.enabled && settings.last_sent_unix.is_none() {
        if should_defer_empty_initial_ping(settings, profile_count, uptime) {
            return INITIAL_EMPTY_DEFER
                .saturating_sub(uptime)
                .max(Duration::from_secs(1));
        }
        return INITIAL_EMPTY_DEFER;
    }
    HEARTBEAT_CHECK_INTERVAL
}

pub(super) const fn session_minutes_bucket(elapsed: Duration) -> &'static str {
    match elapsed.as_secs() / 60 {
        0..5 => "<5m",
        5..30 => "5-30m",
        30..120 => "30m-2h",
        _ => "2h+",
    }
}

pub(super) fn build_payload(input: PayloadInput<'_>) -> TelemetryPayload {
    let (mut locations, mut harnesses, mut browser_enabled_count) =
        (BTreeSet::new(), BTreeSet::new(), 0usize);
    for p in input.profiles {
        let loc = if p.location.is_local() {
            "local"
        } else if p.is_direct_host() {
            "direct"
        } else {
            "kvm"
        };
        locations.insert(loc);
        harnesses.extend(p.harnesses.keys().map(|h| h.id().to_owned()));
        browser_enabled_count += usize::from(p.has_browser());
    }
    let install_id = (input.settings.telemetry.enabled && !input.env_off)
        .then(|| input.settings.telemetry.install_id.clone())
        .flatten()
        .unwrap_or_else(|| PREVIEW_INSTALL_ID_PLACEHOLDER.to_owned());
    let exit_modes = collect_exit_modes(input.settings, input.profiles, input.proxies);
    let feature_flags = collect_feature_flags(input.settings, input.profiles, input.proxies);
    let connected_editors = collect_connected_editors(input.settings);
    let onboarding_milestones =
        collect_onboarding_milestones(input.settings, input.profiles, input.has_image);
    let first_run_error = resolve_first_run_error(input.settings, &onboarding_milestones);
    TelemetryPayload {
        schema_version: 1,
        event: "heartbeat",
        install_id,
        app_version: env!("CARGO_PKG_VERSION"),
        os: telemetry_os(),
        arch: std::env::consts::ARCH,
        locale: input.settings.language.map_or("en", Language::as_str).to_owned(),
        profile_count: input.profiles.len(),
        location_types: locations.into_iter().collect(),
        installed_harnesses: harnesses.into_iter().collect(),
        browser_enabled_count,
        session_minutes_bucket: session_minutes_bucket(input.uptime),
        exit_modes,
        install_channel: input.install_channel,
        feature_flags,
        connected_editors,
        onboarding_milestones,
        first_run_error,
    }
}

pub(super) fn validate_error_report_json(json: &str) -> CommandResult<()> {
    if json.len() > MAX_TELEMETRY_BODY_BYTES {
        return Err(CommandError::internal("error report exceeds 16 KiB limit"));
    }
    let val: serde_json::Value =
        serde_json::from_str(json).map_err(|_| CommandError::internal("invalid error report JSON"))?;
    if !val.is_object() {
        return Err(CommandError::internal("error report must be a JSON object"));
    }
    Ok(())
}
