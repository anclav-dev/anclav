//! Throttled reporting of built-in terminal input activity to `anclav-vmm`.
//!
//! Keystrokes in the embedded terminal must never block on control-socket IPC
//! or spam the VMM on every character. Each profile is notified at most once
//! per [`COOLDOWN`] on a detached background thread.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use anclav_domain::{IdleReason, ProfileId};
use tauri::Manager;
use crate::AppHandle;

use crate::Shared;

/// Minimum interval between [`IdleReason::Terminal`] touches for the same profile.
pub const COOLDOWN: Duration = Duration::from_secs(15);

#[derive(Debug)]
pub struct TerminalActivity {
    cooldown: Duration,
    last: Mutex<HashMap<ProfileId, Instant>>,
}

impl Default for TerminalActivity {
    fn default() -> Self {
        Self::new(COOLDOWN)
    }
}

impl TerminalActivity {
    pub fn new(cooldown: Duration) -> Self {
        Self {
            cooldown,
            last: Mutex::default(),
        }
    }

    /// Returns `true` if `profile_id` has not been touched within `self.cooldown`,
    /// recording `now` when allowed.
    pub fn should_touch(&self, profile_id: &ProfileId, now: Instant) -> bool {
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(&prev) = last.get(profile_id)
            && now.saturating_duration_since(prev) < self.cooldown
        {
            return false;
        }
        last.insert(profile_id.clone(), now);
        true
    }

    /// Validates `profile_id` before consulting the cooldown map so invalid IDs
    /// never allocate entries in `last`.
    pub fn claim_touch(&self, profile_id: &str, now: Instant) -> Option<ProfileId> {
        let pid = ProfileId::try_from(profile_id).ok()?;
        self.should_touch(&pid, now).then_some(pid)
    }
}

/// Schedules a best-effort [`IdleReason::Terminal`] activity touch off the
/// keystroke path when `profile_id` is valid and past its cooldown.
pub fn touch_if_due(app: &AppHandle, shared: &Shared, profile_id: &str) {
    let Some(pid) = shared.terminal_activity.claim_touch(profile_id, Instant::now()) else {
        return;
    };
    let app = app.clone();
    let _ = std::thread::Builder::new()
        .name("terminal-idle-touch".into())
        .spawn(move || {
            let shared = app.state::<Shared>();
            let core = &shared.core;
            if let Ok(profile) = core.profile(pid.as_str())
                && !profile.location.is_local()
            {
                core.prepare_secrets();
            }
            let _ = core.machines().touch_activity(&pid, IdleReason::Terminal);
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn throttle_allows_first_touch_then_respects_per_profile_cooldown() {
        let activity = TerminalActivity::new(Duration::from_secs(15));
        let t0 = Instant::now();

        assert!(activity.claim_touch("alpha", t0).is_some());
        assert!(
            activity
                .claim_touch("alpha", t0 + Duration::from_secs(1))
                .is_none()
        );
        assert!(
            activity
                .claim_touch("alpha", t0 + Duration::from_secs(14))
                .is_none()
        );
        // Another profile has its own independent cooldown.
        assert!(
            activity
                .claim_touch("beta", t0 + Duration::from_secs(1))
                .is_some()
        );
        assert!(
            activity
                .claim_touch("beta", t0 + Duration::from_secs(15))
                .is_none()
        );

        // Once the cooldown elapses, alpha is allowed again and resets its window.
        let t1 = t0 + Duration::from_secs(15);
        assert!(activity.claim_touch("alpha", t1).is_some());
        assert!(
            activity
                .claim_touch("alpha", t1 + Duration::from_secs(10))
                .is_none()
        );
        assert!(
            activity
                .claim_touch("alpha", t1 + Duration::from_secs(15))
                .is_some()
        );
    }

    #[test]
    fn invalid_profile_id_does_not_allocate_in_throttle_map() {
        let activity = TerminalActivity::new(Duration::from_secs(15));
        let now = Instant::now();

        for invalid in ["", "../escape", "UPPER", "bad id"] {
            assert!(activity.claim_touch(invalid, now).is_none());
        }
        assert!(activity.last.lock().unwrap().is_empty());
    }
}
