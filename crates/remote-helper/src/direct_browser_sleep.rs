//! Idle browser sleep tracker for `DirectHost` VPS workspaces (ADR 0033).
//!
//! Mirrors the VMM idle browser sleep contract without proxying 60fps VNC:
//! tracks `browser_sleep_after` (from `ControlRequest::Idle`), a 75-second
//! viewer lease (`ControlRequest::BrowserViewer`), and when the running
//! browser became unviewed, closing Camoufox cleanly once the limit elapses.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use crate::direct_browser::DirectBrowser;

/// Lease TTL for an active desktop browser viewport or MCP browser controller.
pub(crate) const VIEWER_LEASE_TTL: Duration = Duration::from_secs(75);
/// Periodic sweep cadence in the dedicated background sweeper thread.
pub(crate) const SWEEP_INTERVAL: Duration = Duration::from_secs(15);
const SWEEP_POLL: Duration = Duration::from_millis(250);

#[derive(Debug, Default)]
pub(crate) struct BrowserSleepTracker {
    sleep_after: Option<Duration>,
    viewer_lease_until: Option<Instant>,
    unviewed_since: Option<Instant>,
}

impl BrowserSleepTracker {
    pub(crate) fn set_policy(&mut self, browser_sleep_after_ms: Option<u64>, now: Instant) {
        let newly_enabled = self.sleep_after.is_none() && browser_sleep_after_ms.is_some();
        self.sleep_after = browser_sleep_after_ms.map(Duration::from_millis);
        if newly_enabled && self.unviewed_since.is_some() {
            self.unviewed_since = Some(now);
        }
    }

    pub(crate) fn set_viewer(&mut self, active: bool, now: Instant) {
        if active {
            self.viewer_lease_until = Some(now + VIEWER_LEASE_TTL);
            self.unviewed_since = None;
        } else {
            self.viewer_lease_until = None;
            self.unviewed_since = Some(now);
        }
    }

    pub(crate) fn note_browser_open(&mut self, now: Instant) {
        if self.viewer_lease_until.is_some_and(|until| now < until) {
            self.unviewed_since = None;
        } else {
            self.viewer_lease_until = None;
            self.unviewed_since = Some(now);
        }
    }

    pub(crate) fn note_browser_closed(&mut self) {
        self.unviewed_since = None;
    }

    /// Returns `Some(unused)` once an unviewed running browser has exceeded `sleep_after`.
    pub(crate) fn should_sleep(&mut self, browser_running: bool, now: Instant) -> Option<Duration> {
        if !browser_running {
            self.unviewed_since = None;
            return None;
        }
        if let Some(until) = self.viewer_lease_until {
            if now < until {
                self.unviewed_since = None;
                return None;
            }
            self.viewer_lease_until = None;
            self.unviewed_since = Some(until);
        }
        let since = *self.unviewed_since.get_or_insert(now);
        let limit = self.sleep_after?;
        let unused = now.saturating_duration_since(since);
        if unused >= limit {
            self.unviewed_since = None;
            Some(unused)
        } else {
            None
        }
    }
}

/// Spawns a dedicated background thread that periodically sweeps an unviewed
/// Direct VPS browser so `browser.close()` never blocks `ctrl_listener.accept()`.
pub(crate) fn spawn_sweeper(
    browser: Arc<Mutex<DirectBrowser>>,
    tracker: Arc<Mutex<BrowserSleepTracker>>,
    stop: Arc<AtomicBool>,
) {
    let _ = thread::Builder::new()
        .name("direct-browser-sleep".into())
        .spawn(move || {
            let mut last_sweep = Instant::now();
            while !stop.load(Ordering::Relaxed) {
                thread::sleep(SWEEP_POLL);
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                if last_sweep.elapsed() >= SWEEP_INTERVAL {
                    last_sweep = Instant::now();
                    sweep_idle_browser(&browser, &tracker);
                }
            }
        });
}

/// Checks whether the Direct VPS browser has been unviewed past its sleep timeout and closes it.
pub(crate) fn sweep_idle_browser(browser: &Mutex<DirectBrowser>, tracker: &Mutex<BrowserSleepTracker>) {
    let mut b = browser.lock().unwrap_or_else(PoisonError::into_inner);
    let running = b.is_running();
    let unused = tracker
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .should_sleep(running, Instant::now());
    if let Some(unused) = unused {
        b.close_unused(unused);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    #[test]
    fn sleeps_unviewed_browser_once_timeout_elapses_and_ignores_stopped_browser() {
        let t0 = Instant::now();
        let mut tracker = BrowserSleepTracker::default();
        tracker.set_policy(Some(600_000), t0);

        // Not running -> never sleeps.
        assert!(tracker.should_sleep(false, t0 + secs(900)).is_none());

        // Opens with 0 viewers -> sleeps at 600s, not at 599s.
        tracker.note_browser_open(t0);
        assert!(tracker.should_sleep(true, t0 + secs(599)).is_none());
        assert_eq!(tracker.should_sleep(true, t0 + secs(600)), Some(secs(600)));

        // Policy disabled -> never sleeps.
        tracker.set_policy(None, t0 + secs(600));
        tracker.note_browser_open(t0 + secs(600));
        assert!(tracker.should_sleep(true, t0 + secs(5_000)).is_none());
    }

    #[test]
    fn active_viewer_lease_blocks_sleep_and_expires_after_75s_on_crash() {
        let t0 = Instant::now();
        let mut tracker = BrowserSleepTracker::default();
        tracker.set_policy(Some(120_000), t0);
        tracker.note_browser_open(t0);

        // Renewing lease every 60s blocks sleep well past 120s.
        for i in 0..4u64 {
            let now = t0 + secs(i * 60);
            tracker.set_viewer(true, now);
            assert!(tracker.should_sleep(true, now + secs(59)).is_none());
        }

        // Viewer crashes after final refresh at t0 + 240s (never sends `active: false`).
        let last_refresh = t0 + secs(240);
        tracker.set_viewer(true, last_refresh);
        assert!(tracker.should_sleep(true, last_refresh + secs(74)).is_none());

        // Lease expires at +75s; browser stays open for 119s after expiry and sleeps at +120s.
        let lease_end = last_refresh + VIEWER_LEASE_TTL;
        assert!(tracker.should_sleep(true, lease_end + secs(119)).is_none());
        assert_eq!(tracker.should_sleep(true, lease_end + secs(120)), Some(secs(120)));
    }

    #[test]
    fn viewer_disconnect_starts_browser_sleep_timer_immediately() {
        let t0 = Instant::now();
        let mut tracker = BrowserSleepTracker::default();
        tracker.set_policy(Some(120_000), t0);
        tracker.note_browser_open(t0);
        tracker.set_viewer(true, t0);

        // Explicit disconnect at t0 + 20s starts countdown immediately (not at t0 + 75s).
        let disconnect = t0 + secs(20);
        tracker.set_viewer(false, disconnect);
        assert!(tracker.should_sleep(true, disconnect + secs(119)).is_none());
        assert_eq!(
            tracker.should_sleep(true, disconnect + secs(120)),
            Some(secs(120))
        );
    }

    #[test]
    fn enabling_policy_resets_unviewed_timer_instead_of_instant_sleep() {
        let t0 = Instant::now();
        let mut tracker = BrowserSleepTracker::default();
        tracker.note_browser_open(t0);

        // Browser sits unviewed for 30 minutes while policy is disabled.
        assert!(tracker.should_sleep(true, t0 + secs(1_800)).is_none());

        // Enabling a 10-minute sleep policy starts a fresh 10-minute countdown.
        let enabled_at = t0 + secs(1_800);
        tracker.set_policy(Some(600_000), enabled_at);
        assert!(tracker.should_sleep(true, enabled_at).is_none());
        assert!(tracker.should_sleep(true, enabled_at + secs(599)).is_none());
        assert_eq!(
            tracker.should_sleep(true, enabled_at + secs(600)),
            Some(secs(600))
        );
    }
}
