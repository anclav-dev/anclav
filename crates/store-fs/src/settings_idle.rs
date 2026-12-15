//! Idle auto-stop, browser sleep, tab discarding, and laptop battery settings (ADR 0033).

use std::time::Duration;

use anclav_app::IdlePolicy;
use serde::{Deserialize, Serialize};

/// Half an hour without use: a break, not a pause.
const DEFAULT_STOP_AFTER_S: u32 = 30 * 60;
/// Three minutes without use: whatever ran is done for now; the next use reads
/// its files again from the disk (a browser reopens in ~1 s instead of 0.3 s).
const DEFAULT_GIVE_BACK_AFTER_S: u32 = 3 * 60;
/// Ten minutes without any browser viewer or MCP activity before sleeping Camoufox.
const DEFAULT_BROWSER_SLEEP_AFTER_S: u32 = 10 * 60;
/// Fifteen minutes of inactivity before discarding background browser tabs.
const DEFAULT_TAB_DISCARD_AFTER_S: u32 = 15 * 60;
/// Shorter local VM idle timeout when running on laptop battery.
const DEFAULT_BATTERY_STOP_AFTER_S: u32 = 10 * 60;

/// What a running machine does when host activity probes and guards see it go idle
/// (ADR 0033).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent idle and battery power switches persisted in settings.json"
)]
pub struct IdleSettings {
    /// It stops, the orderly way, after `stop_after_s`.
    pub stop: bool,
    pub stop_after_s: u32,
    /// It gives the host back what memory it can after `give_back_after_s`.
    pub give_back_memory: bool,
    pub give_back_after_s: u32,
    /// Gracefully closes an unviewed browser after `browser_sleep_after_s` (session preserved).
    pub browser_sleep: bool,
    pub browser_sleep_after_s: u32,
    /// Discards inactive background browser tabs after `tab_discard_after_s`.
    pub tab_discard: bool,
    pub tab_discard_after_s: u32,
    /// Uses `min(stop_after_s, battery_stop_after_s)` for local VMs while on battery.
    pub battery_shorter_idle: bool,
    pub battery_stop_after_s: u32,
    /// Gracefully stops local VMs when unplugged and battery drops to or below this percent (`0` = Off).
    pub low_battery_stop_percent: u8,
}

impl Default for IdleSettings {
    fn default() -> Self {
        Self {
            stop: true,
            stop_after_s: DEFAULT_STOP_AFTER_S,
            give_back_memory: true,
            give_back_after_s: DEFAULT_GIVE_BACK_AFTER_S,
            browser_sleep: true,
            browser_sleep_after_s: DEFAULT_BROWSER_SLEEP_AFTER_S,
            tab_discard: true,
            tab_discard_after_s: DEFAULT_TAB_DISCARD_AFTER_S,
            battery_shorter_idle: true,
            battery_stop_after_s: DEFAULT_BATTERY_STOP_AFTER_S,
            low_battery_stop_percent: 0,
        }
    }
}

impl IdleSettings {
    #[must_use]
    pub fn policy(&self) -> IdlePolicy {
        self.policy_for(false)
    }

    #[must_use]
    pub fn policy_for(&self, on_battery: bool) -> IdlePolicy {
        let stop_after = self.stop.then(|| {
            let s = if on_battery && self.battery_shorter_idle {
                self.stop_after_s.min(self.battery_stop_after_s)
            } else {
                self.stop_after_s
            };
            Duration::from_secs(u64::from(s))
        });
        IdlePolicy {
            give_back_after: self
                .give_back_memory
                .then(|| Duration::from_secs(u64::from(self.give_back_after_s))),
            stop_after,
            keep_awake: false,
            browser_sleep_after: self
                .browser_sleep
                .then(|| Duration::from_secs(u64::from(self.browser_sleep_after_s))),
        }
    }

    #[must_use]
    pub const fn tab_discard_minutes(&self) -> u32 {
        if self.tab_discard {
            let m = self.tab_discard_after_s / 60;
            if m == 0 { 1 } else { m }
        } else {
            0
        }
    }
}
