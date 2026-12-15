//! Throttled best-effort `browser_viewer` lease renewal for MCP browser actions (ADR 0033).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use anclav_app::MachineRuntime;
use anclav_domain::ProfileId;

use crate::ctx::Ctx;

/// Minimum interval between `browser_viewer(id, true)` pings per profile (lease TTL is 75s).
const LEASE_RENEW_INTERVAL: Duration = Duration::from_secs(20);

fn lease_map() -> &'static Mutex<HashMap<ProfileId, Instant>> {
    static MAP: OnceLock<Mutex<HashMap<ProfileId, Instant>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Returns `true` if enough time has elapsed since the previous renewal for `id`,
/// recording `now` when returning `true`.
pub(crate) fn should_renew(
    last_sent: &mut HashMap<ProfileId, Instant>,
    id: &ProfileId,
    now: Instant,
) -> bool {
    if let Some(&prev) = last_sent.get(id)
        && now.saturating_duration_since(prev) < LEASE_RENEW_INTERVAL
    {
        return false;
    }
    last_sent.insert(id.clone(), now);
    true
}

/// Sends a throttled (every 20s per profile), best-effort `browser_viewer(id, true)` ping
/// so `Sleep idle browser` never closes the browser during active MCP agent control.
pub(crate) fn renew_browser_viewer(ctx: &Ctx, id: &ProfileId) {
    let now = Instant::now();
    let send = {
        let mut map = lease_map().lock().unwrap_or_else(PoisonError::into_inner);
        should_renew(&mut map, id, now)
    };
    if send {
        let _ = ctx.runtime.browser_viewer(id, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn throttle_renews_every_20s_independently_per_profile() {
        let a = ProfileId::try_from("alpha").unwrap();
        let b = ProfileId::try_from("beta").unwrap();
        let t0 = Instant::now();
        let mut map = HashMap::new();

        assert!(should_renew(&mut map, &a, t0));
        assert!(!should_renew(&mut map, &a, t0 + Duration::from_secs(19)));
        assert!(should_renew(&mut map, &b, t0 + Duration::from_secs(5)));
        assert!(should_renew(&mut map, &a, t0 + Duration::from_secs(20)));
        assert!(!should_renew(&mut map, &b, t0 + Duration::from_secs(24)));
        assert!(should_renew(&mut map, &b, t0 + Duration::from_secs(25)));
    }
}
