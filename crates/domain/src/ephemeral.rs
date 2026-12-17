//! Disposable VM (`anclav run`) identifiers and human-readable TTL parsing.
//!
//! Pure domain logic: no clocks, no I/O, no global randomness.

use std::fmt::Write as _;
use std::time::Duration;

use rand::Rng;
use thiserror::Error;

use crate::ProfileId;

const SECS_PER_MINUTE: u64 = 60;
const SECS_PER_HOUR: u64 = 60 * SECS_PER_MINUTE;
const SECS_PER_DAY: u64 = 24 * SECS_PER_HOUR;

/// Minimum allowed TTL for a disposable VM (1 minute).
pub const EPHEMERAL_TTL_MIN_SECS: u64 = SECS_PER_MINUTE;
/// Maximum allowed TTL for a disposable VM (24 hours).
pub const EPHEMERAL_TTL_MAX_SECS: u64 = 24 * SECS_PER_HOUR;
/// Prefix used for generated disposable profile IDs (`disp-<hex>`).
pub const EPHEMERAL_ID_PREFIX: &str = "disp-";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum TtlError {
    #[error("invalid ttl: expected a duration like 15m, 2h, 1h30m, or 1d")]
    Invalid,
    #[error("ttl must be greater than zero")]
    Zero,
    #[error("ttl is too large (overflow)")]
    Overflow,
    #[error("ttl must be at least 1m (60s)")]
    TooShort,
    #[error("ttl must be at most 24h (1d)")]
    TooLong,
}

/// Parses a human-readable TTL duration (`60s`, `15m`, `2h`, `1h30m`, `1d`),
/// bounded to `1m..=24h`. Rejects zero, overflow, negative values, duplicate
/// units, and garbage input.
pub fn parse_ephemeral_ttl(raw: &str) -> Result<Duration, TtlError> {
    let s = raw.trim();
    if s.is_empty() {
        return Err(TtlError::Invalid);
    }
    let bytes = s.as_bytes();
    let mut i = 0;
    let mut total: u64 = 0;
    let mut seen_units: u8 = 0;

    while i < bytes.len() {
        let num_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == num_start || i >= bytes.len() {
            return Err(TtlError::Invalid);
        }
        let value = parse_u64_digits(&s[num_start..i])?;
        let (unit_bit, multiplier) = match bytes[i] {
            b's' => (1_u8 << 0, 1_u64),
            b'm' => (1_u8 << 1, SECS_PER_MINUTE),
            b'h' => (1_u8 << 2, SECS_PER_HOUR),
            b'd' => (1_u8 << 3, SECS_PER_DAY),
            _ => return Err(TtlError::Invalid),
        };
        if (seen_units & unit_bit) != 0 {
            return Err(TtlError::Invalid);
        }
        seen_units |= unit_bit;
        let segment = value.checked_mul(multiplier).ok_or(TtlError::Overflow)?;
        total = total.checked_add(segment).ok_or(TtlError::Overflow)?;
        i += 1;
    }

    if total == 0 {
        return Err(TtlError::Zero);
    }
    if total < EPHEMERAL_TTL_MIN_SECS {
        return Err(TtlError::TooShort);
    }
    if total > EPHEMERAL_TTL_MAX_SECS {
        return Err(TtlError::TooLong);
    }
    Ok(Duration::from_secs(total))
}

fn parse_u64_digits(digits: &str) -> Result<u64, TtlError> {
    let mut acc: u64 = 0;
    for b in digits.bytes() {
        let d = u64::from(b - b'0');
        acc = acc
            .checked_mul(10)
            .and_then(|v| v.checked_add(d))
            .ok_or(TtlError::Overflow)?;
    }
    Ok(acc)
}

/// Formats a TTL duration compactly for status lines (e.g. `2h`, `15m`, `1h30m`).
pub fn format_ttl(duration: Duration) -> String {
    let mut rem = duration.as_secs();
    if rem == 0 {
        return "0s".to_owned();
    }
    let mut out = String::new();
    let hours = rem / SECS_PER_HOUR;
    rem %= SECS_PER_HOUR;
    let minutes = rem / SECS_PER_MINUTE;
    let seconds = rem % SECS_PER_MINUTE;
    if hours > 0 {
        let _ = write!(out, "{hours}h");
    }
    if minutes > 0 {
        let _ = write!(out, "{minutes}m");
    }
    if seconds > 0 {
        let _ = write!(out, "{seconds}s");
    }
    out
}

/// Generates a fresh disposable profile id (`disp-<8 hex chars>`).
pub fn ephemeral_profile_id(rng: &mut impl Rng) -> ProfileId {
    let suffix: u32 = rng.random();
    let raw = format!("{EPHEMERAL_ID_PREFIX}{suffix:08x}");
    ProfileId::try_from(raw).unwrap_or_else(|_| unreachable!("disp-<8 hex> is always a valid ProfileId"))
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;
    use crate::{
        Components, Device, EntryOverride, ExitPin, HostBuildMode, JournalSettings, Location, Presets,
        Profile, PublicExit, Resources,
    };

    #[test]
    fn parses_valid_ttls_within_bounds() {
        assert_eq!(parse_ephemeral_ttl("60s"), Ok(Duration::from_secs(60)));
        assert_eq!(parse_ephemeral_ttl("90s"), Ok(Duration::from_secs(90)));
        assert_eq!(parse_ephemeral_ttl("1m"), Ok(Duration::from_secs(60)));
        assert_eq!(parse_ephemeral_ttl("15m"), Ok(Duration::from_secs(900)));
        assert_eq!(parse_ephemeral_ttl("2h"), Ok(Duration::from_secs(7200)));
        assert_eq!(parse_ephemeral_ttl("1h30m"), Ok(Duration::from_secs(5400)));
        assert_eq!(parse_ephemeral_ttl("24h"), Ok(Duration::from_secs(86_400)));
        assert_eq!(parse_ephemeral_ttl("1d"), Ok(Duration::from_secs(86_400)));
        assert_eq!(parse_ephemeral_ttl("  15m  "), Ok(Duration::from_secs(900)));
    }

    #[test]
    fn rejects_out_of_range_zero_overflow_and_garbage_ttls() {
        assert_eq!(parse_ephemeral_ttl("0s"), Err(TtlError::Zero));
        assert_eq!(parse_ephemeral_ttl("0m"), Err(TtlError::Zero));
        assert_eq!(parse_ephemeral_ttl("0h0m"), Err(TtlError::Zero));

        assert_eq!(parse_ephemeral_ttl("1s"), Err(TtlError::TooShort));
        assert_eq!(parse_ephemeral_ttl("30s"), Err(TtlError::TooShort));
        assert_eq!(parse_ephemeral_ttl("59s"), Err(TtlError::TooShort));

        assert_eq!(parse_ephemeral_ttl("86401s"), Err(TtlError::TooLong));
        assert_eq!(parse_ephemeral_ttl("25h"), Err(TtlError::TooLong));
        assert_eq!(parse_ephemeral_ttl("1d1s"), Err(TtlError::TooLong));
        assert_eq!(parse_ephemeral_ttl("2d"), Err(TtlError::TooLong));

        assert_eq!(
            parse_ephemeral_ttl("999999999999999999999h"),
            Err(TtlError::Overflow)
        );
        assert_eq!(
            parse_ephemeral_ttl("18446744073709551615m"),
            Err(TtlError::Overflow)
        );

        for bad in [
            "",
            "   ",
            "15",
            "m",
            "-5m",
            "+5m",
            "1.5h",
            "15M",
            "2H",
            "1w",
            "1m1m",
            "1h30",
            "abc",
            "15m garbage",
        ] {
            assert_eq!(parse_ephemeral_ttl(bad), Err(TtlError::Invalid), "input: {bad:?}");
        }
    }

    #[test]
    fn formats_ttl_cleanly() {
        assert_eq!(format_ttl(Duration::from_secs(60)), "1m");
        assert_eq!(format_ttl(Duration::from_secs(90)), "1m30s");
        assert_eq!(format_ttl(Duration::from_secs(7200)), "2h");
        assert_eq!(format_ttl(Duration::from_secs(5400)), "1h30m");
        assert_eq!(format_ttl(Duration::from_secs(86_400)), "24h");
    }

    #[test]
    fn generates_distinct_disp_profile_ids() {
        let mut rng = StdRng::seed_from_u64(7);
        let a = ephemeral_profile_id(&mut rng);
        let b = ephemeral_profile_id(&mut rng);
        assert!(a.as_str().starts_with(EPHEMERAL_ID_PREFIX));
        assert_eq!(a.as_str().len(), EPHEMERAL_ID_PREFIX.len() + 8);
        assert_ne!(a, b);
    }

    #[test]
    fn profile_ephemeral_fields_round_trip_and_check_expiry() {
        let mut rng = StdRng::seed_from_u64(9);
        let mut p = Profile {
            id: ephemeral_profile_id(&mut rng),
            name: "disp-test".into(),
            device: Device::generate(&mut rng, ""),
            resources: Resources::default(),
            device_revision: 1,
            exit: PublicExit::None,
            entry: EntryOverride::default(),
            exit_pin: ExitPin::Off,
            projects: vec![],
            presets: Presets::default(),
            browser: None,
            components: Components::default(),
            vault_id: None,
            harnesses: std::collections::BTreeMap::new(),
            signs_in: std::collections::BTreeSet::new(),
            accounts: std::collections::BTreeMap::new(),
            forget_other_accounts: false,
            providers: std::collections::BTreeSet::new(),
            endpoints: vec![],
            endpoint_keys: std::collections::BTreeSet::new(),
            claude_code_endpoint: None,
            variables: std::collections::BTreeSet::new(),
            location: Location::Local,
            runtime_mode: crate::server::ServerMode::MicroVm,
            encrypted: false,
            journal: JournalSettings::default(),
            folder: None,
            icon: None,
            color: None,
            host_build_mode: HostBuildMode::Off,
            persona_enabled: false,
            agents_enabled: false,
            vault_enabled: false,
            pinned_ports: vec![],
            ephemeral: false,
            ephemeral_expires_at: None,
            notes: None,
            tags: vec![],
            keep_awake: false,
        };
        let plain_json = serde_json::to_value(&p).unwrap();
        assert!(plain_json.get("ephemeral").is_none());
        assert!(plain_json.get("ephemeral_expires_at").is_none());
        assert!(!p.is_expired_ephemeral(u64::MAX));

        // Non-ephemeral profile with stale expires_at is never considered expired.
        p.ephemeral_expires_at = Some(100);
        assert!(!p.is_expired_ephemeral(200));

        // Ephemeral without expiry is not auto-expired by clock.
        p.ephemeral = true;
        p.ephemeral_expires_at = None;
        assert!(!p.is_expired_ephemeral(200));

        // Ephemeral with expiry expires at now >= expires_at.
        p.ephemeral_expires_at = Some(1_700_000_500);
        assert!(!p.is_expired_ephemeral(1_700_000_499));
        assert!(p.is_expired_ephemeral(1_700_000_500));
        assert!(p.is_expired_ephemeral(1_700_000_900));

        let round_tripped: Profile = serde_json::from_value(serde_json::to_value(&p).unwrap()).unwrap();
        assert!(round_tripped.ephemeral);
        assert_eq!(round_tripped.ephemeral_expires_at, Some(1_700_000_500));
    }
}
