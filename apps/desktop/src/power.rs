//! Laptop battery & AC power monitor (ADR 0033, Stage 2).
//!
//! Reads host battery status strictly without `unsafe`:
//! - macOS: `/usr/bin/pmset -g batt`
//! - Linux: `/sys/class/power_supply/*`
//!
//! Skips OS polling completely when both `battery_shorter_idle` and
//! `low_battery_stop_percent` are disabled so desktops and opt-out users incur
//! zero subprocesses or wakeups.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

use anclav_app::{ProfileStore, RuntimeStatus};
use tauri::Manager;
use crate::AppHandle;

use crate::{Shared, app_log};

const POLL_EVERY: Duration = Duration::from_secs(60);
/// Battery percentage must climb this far above the stop threshold (or return
/// to AC power) before low-battery protection can trigger again.
const LOW_BATTERY_HYSTERESIS_PERCENT: u8 = 5;

/// Snapshot of host laptop battery state (`None` on desktop hosts with no battery).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatteryStatus {
    pub on_battery: bool,
    pub percent: Option<u8>,
}

/// Outcome of one power monitor reading after applying state transitions and hysteresis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PowerTick {
    pub on_battery_changed: Option<bool>,
    pub trigger_low_battery: Option<u8>,
}

/// Tracks host laptop power transitions and low-battery stop hysteresis.
#[derive(Debug, Default)]
pub struct PowerMonitor {
    on_battery: AtomicBool,
    low_battery_tripped: AtomicBool,
    wake_lock: Mutex<bool>,
    wake_cv: Condvar,
}

impl PowerMonitor {
    /// Whether the host is currently running on laptop battery power.
    pub fn on_battery(&self) -> bool {
        self.on_battery.load(Ordering::Acquire)
    }

    /// Wakes the background power monitor immediately (e.g. after battery settings change).
    pub fn wake(&self) {
        *self.wake_lock.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.wake_cv.notify_all();
    }

    pub(crate) fn wait_poll(&self, timeout: Duration) {
        let guard = self.wake_lock.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut guard, _) = self
            .wake_cv
            .wait_timeout_while(guard, timeout, |woken| !*woken)
            .unwrap_or_else(PoisonError::into_inner);
        *guard = false;
    }

    /// Starts the background `"power-monitor"` thread polling every 60 seconds.
    /// Skipped in test copies (`ANCLAV_TEST_WINDOW=1`).
    pub fn start(app: AppHandle) {
        if crate::window::test_copy() {
            return;
        }
        let spawned = std::thread::Builder::new()
            .name("power-monitor".into())
            .spawn(move || {
                loop {
                    poll_once(&app);
                    app.state::<Shared>().power.wait_poll(POLL_EVERY);
                }
            });
        if let Err(e) = spawned {
            eprintln!("anclav: power monitor did not start: {e}");
        }
    }

    fn reset_when_disabled(&self) {
        self.on_battery.store(false, Ordering::Release);
        self.low_battery_tripped.store(false, Ordering::Release);
    }

    /// Updates cached power state and evaluates low-battery hysteresis for one poll.
    pub(crate) fn apply_reading(&self, status: Option<BatteryStatus>, threshold: u8) -> PowerTick {
        let on_battery = status.is_some_and(|s| s.on_battery);
        let percent = status.and_then(|s| s.percent);
        let prev = self.on_battery.swap(on_battery, Ordering::AcqRel);
        let on_battery_changed = (prev != on_battery).then_some(on_battery);

        let trigger_low_battery = if threshold == 0 || !on_battery {
            self.low_battery_tripped.store(false, Ordering::Release);
            None
        } else if let Some(pct) = percent {
            if pct <= threshold {
                (!self.low_battery_tripped.swap(true, Ordering::AcqRel)).then_some(pct)
            } else {
                if pct >= threshold.saturating_add(LOW_BATTERY_HYSTERESIS_PERCENT) {
                    self.low_battery_tripped.store(false, Ordering::Release);
                }
                None
            }
        } else {
            None
        };

        PowerTick {
            on_battery_changed,
            trigger_low_battery,
        }
    }
}

fn poll_once(app: &AppHandle) {
    let shared = app.state::<Shared>();
    // Unreadable settings change nothing: the machines keep the policy they run with.
    let Ok(settings) = shared.core.settings.load() else {
        return;
    };
    if !settings.idle.battery_shorter_idle && settings.idle.low_battery_stop_percent == 0 {
        shared.power.reset_when_disabled();
        return;
    }
    let status = read_battery_status();
    let tick = shared
        .power
        .apply_reading(status, settings.idle.low_battery_stop_percent);
    if let Some(on_battery) = tick.on_battery_changed
        && settings.idle.battery_shorter_idle
        && let Err(e) = shared
            .core
            .machines()
            .apply_local_idle(settings.idle.policy_for(on_battery))
    {
        let _ = app_log::append(&shared.core.layout.app_log(), "power-monitor", &e.to_string());
    }
    if let Some(percent) = tick.trigger_low_battery {
        stop_local_machines_for_low_battery(app, &shared, percent);
    }
}

fn stop_local_machines_for_low_battery(app: &AppHandle, shared: &Shared, percent: u8) {
    let Ok(profiles) = shared.core.profiles.list() else {
        return;
    };
    let mut stopped = 0usize;
    for profile in profiles {
        if !profile.location.is_local() || profile.is_direct_host() || profile.keep_awake {
            continue;
        }
        let running = matches!(
            shared.core.runtime.reported_status_for(&profile),
            Ok(RuntimeStatus::Running { .. })
        );
        if !running {
            continue;
        }
        if crate::machines::stop_for_low_battery(app, shared, profile.id.to_string(), percent).is_ok() {
            stopped += 1;
        }
    }
    if stopped > 0 {
        shared.notifier.on_low_battery(percent, stopped);
    }
}

#[cfg(target_os = "macos")]
fn read_battery_status() -> Option<BatteryStatus> {
    use std::process::{Command, Stdio};

    let output = Command::new("/usr/bin/pmset")
        .args(["-g", "batt"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_pmset_batt(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(target_os = "linux")]
fn read_battery_status() -> Option<BatteryStatus> {
    parse_linux_power_supply(Path::new("/sys/class/power_supply"))
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn read_battery_status() -> Option<BatteryStatus> {
    None
}

/// Parses `/usr/bin/pmset -g batt` output into laptop battery state (`None` on desktops).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn parse_pmset_batt(output: &str) -> Option<BatteryStatus> {
    let has_battery_power = output.contains("Battery Power");
    let has_ac_power = output.contains("AC Power");
    if !has_battery_power && !has_ac_power {
        return None;
    }
    let percent = output.lines().skip(1).find_map(parse_pmset_percent);
    if !has_battery_power && percent.is_none() {
        return None;
    }
    Some(BatteryStatus {
        on_battery: has_battery_power,
        percent,
    })
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn parse_pmset_percent(line: &str) -> Option<u8> {
    for token in line.split_whitespace() {
        let trimmed = token.trim_end_matches(';');
        if let Some(num) = trimmed.strip_suffix('%')
            && let Ok(pct) = num.parse::<u8>()
        {
            return Some(pct.min(100));
        }
    }
    None
}

/// Reads Linux `/sys/class/power_supply` for system batteries (`None` on desktops).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn parse_linux_power_supply(dir: &Path) -> Option<BatteryStatus> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut found = false;
    let mut discharging = false;
    let mut pct_sum: u32 = 0;
    let mut pct_count: u32 = 0;

    for entry in entries.flatten() {
        let path = entry.path();
        if read_trimmed(&path.join("type")).as_deref() != Some("Battery")
            || read_trimmed(&path.join("scope")).as_deref() == Some("Device")
            || read_trimmed(&path.join("present")).as_deref() == Some("0")
        {
            continue;
        }
        found = true;
        discharging |= read_trimmed(&path.join("status")).as_deref() == Some("Discharging");
        if let Some(pct) = read_trimmed(&path.join("capacity")).and_then(|s| s.parse::<u8>().ok()) {
            pct_sum += u32::from(pct.min(100));
            pct_count += 1;
        }
    }

    if !found {
        return None;
    }
    let percent = if pct_count > 0 {
        u8::try_from(pct_sum / pct_count).ok()
    } else {
        None
    };
    Some(BatteryStatus {
        on_battery: discharging,
        percent,
    })
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn read_trimmed(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok().map(|s| s.trim().to_owned())
}

#[cfg(test)]
#[path = "power_tests.rs"]
mod tests;
