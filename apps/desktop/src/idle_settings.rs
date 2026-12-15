//! Settings → Machines: what a running machine nobody uses does. A change
//! reaches the running machines at once (their VMMs time it), and the stopped
//! ones at their next start.

use std::time::Duration;

use anclav_store_fs::IdleSettings;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::app_log;
use crate::error::CommandResult;
use crate::off_main;
use crate::profile_rows::Scope;
use crate::settings::{AppSettingsView, view};
use crate::views::ProfileDetail;

const SECONDS_PER_MINUTE: u32 = 60;
/// Keeps `stop_after_s` (`>= 120s`) strictly above the 60s grace window so a
/// newly started machine never enters `Grace` immediately at `t = 0`.
const MIN_STOP_MINUTES: u32 = 2;
const MIN_BROWSER_SLEEP_MINUTES: u32 = 1;
const MAX_BROWSER_SLEEP_MINUTES: u32 = 240;
const MIN_TAB_DISCARD_MINUTES: u32 = 1;
const MAX_TAB_DISCARD_MINUTES: u32 = 240;
const MIN_BATTERY_STOP_MINUTES: u32 = 2;
const MAX_BATTERY_STOP_MINUTES: u32 = 240;
const MIN_LOW_BATTERY_PERCENT: u8 = 5;
const MAX_LOW_BATTERY_PERCENT: u8 = 50;
const MIN_SNOOZE_MINUTES: u32 = 1;
const MAX_SNOOZE_MINUTES: u32 = 240;

#[allow(
    clippy::struct_excessive_bools,
    reason = "serialized Settings -> Machines idle, browser sleep, and laptop power toggles"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IdleView {
    /// It stops after `stop_minutes` without use.
    pub stop: bool,
    pub stop_minutes: u32,
    /// It gives its memory back after a few minutes without use.
    pub give_back_memory: bool,
    /// Gracefully closes idle profile browsers with zero active viewers after `browser_sleep_minutes`.
    pub browser_sleep: bool,
    pub browser_sleep_minutes: u32,
    /// Discards inactive background tabs after `tab_discard_minutes`.
    pub tab_discard: bool,
    pub tab_discard_minutes: u32,
    /// Uses a shorter idle stop timeout for local machines when running on laptop battery.
    pub battery_shorter_idle: bool,
    pub battery_stop_minutes: u32,
    /// Stops non-pinned local machines when unplugged at or below this battery percentage (`0` = off).
    pub low_battery_stop_percent: u8,
}

pub fn idle_view(s: &IdleSettings) -> IdleView {
    IdleView {
        stop: s.stop,
        stop_minutes: s.stop_after_s / SECONDS_PER_MINUTE,
        give_back_memory: s.give_back_memory,
        browser_sleep: s.browser_sleep,
        browser_sleep_minutes: s.browser_sleep_after_s / SECONDS_PER_MINUTE,
        tab_discard: s.tab_discard,
        tab_discard_minutes: s.tab_discard_after_s / SECONDS_PER_MINUTE,
        battery_shorter_idle: s.battery_shorter_idle,
        battery_stop_minutes: s.battery_stop_after_s / SECONDS_PER_MINUTE,
        low_battery_stop_percent: s.low_battery_stop_percent,
    }
}

fn clamp_stop_minutes(minutes: u32) -> u32 {
    minutes.max(MIN_STOP_MINUTES)
}

fn clamp_browser_sleep_minutes(minutes: u32) -> u32 {
    minutes.clamp(MIN_BROWSER_SLEEP_MINUTES, MAX_BROWSER_SLEEP_MINUTES)
}

fn clamp_tab_discard_minutes(minutes: u32) -> u32 {
    minutes.clamp(MIN_TAB_DISCARD_MINUTES, MAX_TAB_DISCARD_MINUTES)
}

fn clamp_battery_stop_minutes(minutes: u32) -> u32 {
    minutes.clamp(MIN_BATTERY_STOP_MINUTES, MAX_BATTERY_STOP_MINUTES)
}

fn clamp_low_battery_percent(percent: u8) -> u8 {
    if percent == 0 {
        0
    } else {
        percent.clamp(MIN_LOW_BATTERY_PERCENT, MAX_LOW_BATTERY_PERCENT)
    }
}

fn clamp_snooze_minutes(minutes: u32) -> u32 {
    minutes.clamp(MIN_SNOOZE_MINUTES, MAX_SNOOZE_MINUTES)
}

fn update_minutes(seconds: &mut u32, requested: u32, clamp: fn(u32) -> u32) {
    // A time the page cannot show in whole minutes stays until another is picked.
    if requested != *seconds / SECONDS_PER_MINUTE {
        *seconds = clamp(requested).saturating_mul(SECONDS_PER_MINUTE);
    }
}

#[tauri::command]
pub async fn set_idle(app: AppHandle, value: IdleView) -> CommandResult<AppSettingsView> {
    off_main::run(app, move |_, shared| {
        let core = &shared.core;
        let updated = core.settings.update(|s| {
            s.idle.stop = value.stop;
            s.idle.give_back_memory = value.give_back_memory;
            update_minutes(&mut s.idle.stop_after_s, value.stop_minutes, clamp_stop_minutes);
            s.idle.browser_sleep = value.browser_sleep;
            update_minutes(
                &mut s.idle.browser_sleep_after_s,
                value.browser_sleep_minutes,
                clamp_browser_sleep_minutes,
            );
            s.idle.tab_discard = value.tab_discard;
            update_minutes(
                &mut s.idle.tab_discard_after_s,
                value.tab_discard_minutes,
                clamp_tab_discard_minutes,
            );
            s.idle.battery_shorter_idle = value.battery_shorter_idle;
            update_minutes(
                &mut s.idle.battery_stop_after_s,
                value.battery_stop_minutes,
                clamp_battery_stop_minutes,
            );
            s.idle.low_battery_stop_percent = clamp_low_battery_percent(value.low_battery_stop_percent);
        })?;
        // Saved either way; a machine that missed it gets it at its next start.
        if updated.idle.battery_shorter_idle || updated.idle.low_battery_stop_percent > 0 {
            shared.power.wake();
        }
        let on_battery = shared.power.on_battery();
        if let Err(e) = core.machines().apply_idle_with_power(
            updated.idle.policy_for(on_battery),
            updated.idle.policy_for(false),
        ) {
            let _ = app_log::append(&core.layout.app_log(), "set_idle", &e.to_string());
        }
        view(core)
    })
    .await
}

/// Persists a profile's `keep_awake` override, pushes the effective idle policy
/// to its running VMM, refreshes the profile list, and returns the updated detail.
#[tauri::command]
pub async fn set_profile_keep_awake(
    app: AppHandle,
    id: String,
    keep_awake: bool,
) -> CommandResult<ProfileDetail> {
    off_main::run(app, move |app, shared| {
        let core = &shared.core;
        let existing = core.profile(&id)?;
        if !existing.location.is_local() {
            core.prepare_secrets();
        }
        let settings = core.settings.load().unwrap_or_default();
        let on_battery = existing.location.is_local() && shared.power.on_battery();
        let profile = core
            .machines_with_idle(settings.idle.policy_for(on_battery))
            .set_keep_awake(&existing.id, keep_awake)?;
        let detail = crate::profiles::detail(shared, &profile)?;
        shared
            .machines
            .publish(app, core, &Scope::one(profile.id.as_str()));
        Ok(detail)
    })
    .await
}

/// Postpones a running profile's idle auto-stop by `minutes` (clamped to `1..=240`).
#[tauri::command]
pub async fn snooze_profile_idle(app: AppHandle, id: String, minutes: u32) -> CommandResult<()> {
    off_main::run(app, move |app, shared| {
        let core = &shared.core;
        let profile = core.profile(&id)?;
        if !profile.location.is_local() {
            core.prepare_secrets();
        }
        let settings = core.settings.load().unwrap_or_default();
        let on_battery = profile.location.is_local() && shared.power.on_battery();
        let mins = clamp_snooze_minutes(minutes);
        let duration = Duration::from_secs(u64::from(mins) * u64::from(SECONDS_PER_MINUTE));
        let _ = core
            .machines_with_idle(settings.idle.policy_for(on_battery))
            .snooze_idle(&profile.id, duration)?;
        if profile.location.is_local() {
            shared
                .machines
                .publish(app, core, &Scope::one(profile.id.as_str()));
        } else {
            shared.machines.refresh_server_ids(app, vec![profile.id]);
        }
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_minutes_are_clamped_above_grace_window() {
        assert_eq!(clamp_stop_minutes(0), 2);
        assert_eq!(clamp_stop_minutes(1), 2);
        assert_eq!(clamp_stop_minutes(2), 2);
        assert_eq!(clamp_stop_minutes(30), 30);
    }

    #[test]
    fn stage_two_idle_clamps_cover_browser_sleep_tab_discard_and_battery() {
        assert_eq!(clamp_browser_sleep_minutes(0), 1);
        assert_eq!(clamp_browser_sleep_minutes(10), 10);
        assert_eq!(clamp_browser_sleep_minutes(999), 240);

        assert_eq!(clamp_tab_discard_minutes(0), 1);
        assert_eq!(clamp_tab_discard_minutes(15), 15);
        assert_eq!(clamp_tab_discard_minutes(500), 240);

        assert_eq!(clamp_battery_stop_minutes(0), 2);
        assert_eq!(clamp_battery_stop_minutes(1), 2);
        assert_eq!(clamp_battery_stop_minutes(10), 10);
        assert_eq!(clamp_battery_stop_minutes(999), 240);

        assert_eq!(clamp_low_battery_percent(0), 0);
        assert_eq!(clamp_low_battery_percent(1), 5);
        assert_eq!(clamp_low_battery_percent(5), 5);
        assert_eq!(clamp_low_battery_percent(20), 20);
        assert_eq!(clamp_low_battery_percent(50), 50);
        assert_eq!(clamp_low_battery_percent(80), 50);
    }

    #[test]
    fn idle_view_maps_all_fields_from_settings() {
        let settings = IdleSettings {
            stop: true,
            stop_after_s: 45 * 60,
            give_back_memory: false,
            browser_sleep: true,
            browser_sleep_after_s: 10 * 60,
            tab_discard: true,
            tab_discard_after_s: 15 * 60,
            battery_shorter_idle: true,
            battery_stop_after_s: 12 * 60,
            low_battery_stop_percent: 20,
            ..IdleSettings::default()
        };

        let shown = idle_view(&settings);
        assert_eq!(shown.stop_minutes, 45);
        assert!(!shown.give_back_memory);
        assert!(shown.browser_sleep);
        assert_eq!(shown.browser_sleep_minutes, 10);
        assert!(shown.tab_discard);
        assert_eq!(shown.tab_discard_minutes, 15);
        assert!(shown.battery_shorter_idle);
        assert_eq!(shown.battery_stop_minutes, 12);
        assert_eq!(shown.low_battery_stop_percent, 20);
    }

    #[test]
    fn snooze_minutes_are_clamped_to_supported_range() {
        assert_eq!(clamp_snooze_minutes(0), 1);
        assert_eq!(clamp_snooze_minutes(1), 1);
        assert_eq!(clamp_snooze_minutes(30), 30);
        assert_eq!(clamp_snooze_minutes(240), 240);
        assert_eq!(clamp_snooze_minutes(1_000), 240);
    }
}
