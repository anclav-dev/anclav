//! The machine's wall clock, kept in step with the host's: the machine's own
//! counter stops while the computer sleeps, so after a night with the lid
//! closed it would lag by the night (signed requests, sign-ins, TLS and
//! one-time codes then fail). The host says its time at each connection and
//! when it wakes (`HostMessage::Clock`); the agent runs as root and steps the
//! clock to it.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by the Linux-only modules")
)]

/// A lag below this is left alone: the host's time took a moment to arrive.
const LEEWAY_MS: u64 = 1_000;
/// The machine's clock is stepped back only when it is ahead by more than this:
/// the host's time is a little old when it arrives, so a small lead is that
/// transit, and stepping back by it would make a right clock wrong (files
/// written meanwhile would be dated in the future).
const BACK_LEEWAY_MS: u64 = 5_000;

/// How far the machine's clock (`now_ms`) is from the host's (`host_ms`), in
/// milliseconds, the host's ahead positive; `None` within [`LEEWAY_MS`] behind
/// or [`BACK_LEEWAY_MS`] ahead.
pub fn off_by(now_ms: u64, host_ms: u64) -> Option<i128> {
    let off = i128::from(host_ms) - i128::from(now_ms);
    let leeway = if off < 0 { BACK_LEEWAY_MS } else { LEEWAY_MS };
    (off.unsigned_abs() >= u128::from(leeway)).then_some(off)
}

/// Steps the machine's clock to `host_ms` when it is off by more than the leeway.
#[cfg(target_os = "linux")]
pub fn set(host_ms: u64) {
    use std::time::{SystemTime, UNIX_EPOCH};

    use rustix::time::{ClockId, Timespec, clock_settime};

    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
    let Some(off) = off_by(now_ms, host_ms) else {
        return;
    };
    let (Ok(secs), Ok(nanos)) = (
        i64::try_from(host_ms / 1_000),
        ((host_ms % 1_000) * 1_000_000).try_into(),
    ) else {
        return;
    };
    match clock_settime(
        ClockId::Realtime,
        Timespec {
            tv_sec: secs,
            tv_nsec: nanos,
        },
    ) {
        Ok(()) => eprintln!(
            "guest-agent: clock set to the host's, it was {} s off",
            off / 1_000
        ),
        Err(e) => eprintln!("guest-agent: set the clock: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clock_that_lags_by_a_night_is_stepped_and_a_moments_drift_is_not() {
        let night = 8 * 3_600 * 1_000;
        let now = 1_765_000_000_000;
        assert_eq!(off_by(now, now + night), Some(i128::from(night)));
        assert_eq!(off_by(now, now + 1_000), Some(1_000));
        assert_eq!(off_by(now, now + 999), None);
        // Ahead by the time the host's word took to come: left alone.
        assert_eq!(off_by(now + 3_000, now), None);
        assert_eq!(off_by(now + 4_999, now), None);
        assert_eq!(off_by(now + 5_000, now), Some(-5_000));
        assert_eq!(off_by(0, u64::MAX), Some(i128::from(u64::MAX)));
    }
}
