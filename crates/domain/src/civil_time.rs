//! Pure-Rust UTC civil date/time conversion from Unix timestamps using Howard
//! Hinnant's civil-from-days algorithm (proleptic Gregorian calendar).

const SECS_PER_DAY: i64 = 86_400;
const SECS_PER_HOUR: i64 = 3_600;
const SECS_PER_MIN: i64 = 60;

/// UTC calendar date and wall-clock time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UtcDateTime {
    pub year: i64,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl UtcDateTime {
    /// Converts signed Unix epoch seconds (seconds since `1970-01-01T00:00:00Z`)
    /// into a UTC civil date and time.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "month (1..=12), day (1..=31), hour (0..=23), minute/second (0..=59) always fit in u8"
    )]
    pub const fn from_unix_secs(unix_secs: i64) -> Self {
        let days = unix_secs.div_euclid(SECS_PER_DAY);
        let tod = unix_secs.rem_euclid(SECS_PER_DAY).cast_unsigned();
        let (year, month, day) = civil_from_days(days);
        Self {
            year,
            month,
            day,
            hour: (tod / SECS_PER_HOUR.cast_unsigned()) as u8,
            minute: ((tod % SECS_PER_HOUR.cast_unsigned()) / SECS_PER_MIN.cast_unsigned()) as u8,
            second: (tod % SECS_PER_MIN.cast_unsigned()) as u8,
        }
    }

    /// Converts unsigned Unix epoch seconds into a UTC civil date and time,
    /// clamping values above `i64::MAX`.
    pub const fn from_unix_u64(unix_secs: u64) -> Self {
        let clamped = if unix_secs > i64::MAX as u64 {
            i64::MAX
        } else {
            unix_secs.cast_signed()
        };
        Self::from_unix_secs(clamped)
    }
}

/// Howard Hinnant's civil-from-days algorithm (days since `1970-01-01`).
#[allow(
    clippy::cast_possible_truncation,
    reason = "month is in 1..=12 and day is in 1..=31"
)]
const fn civil_from_days(days: i64) -> (i64, u8, u8) {
    let z = days.saturating_add(719_468);
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097).cast_unsigned();
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe.cast_signed() + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if month <= 2 { 1 } else { 0 };
    (year, month as u8, day as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_epoch_leap_days_and_known_timestamps() {
        assert_eq!(
            UtcDateTime::from_unix_secs(0),
            UtcDateTime {
                year: 1970,
                month: 1,
                day: 1,
                hour: 0,
                minute: 0,
                second: 0,
            }
        );
        // 2000-02-29 00:00:00Z (century leap year)
        assert_eq!(
            UtcDateTime::from_unix_secs(951_782_400),
            UtcDateTime {
                year: 2000,
                month: 2,
                day: 29,
                hour: 0,
                minute: 0,
                second: 0,
            }
        );
        // 2024-02-29 00:00:00Z
        assert_eq!(
            UtcDateTime::from_unix_u64(1_709_164_800),
            UtcDateTime {
                year: 2024,
                month: 2,
                day: 29,
                hour: 0,
                minute: 0,
                second: 0,
            }
        );
        // 2023-11-14 22:13:20Z
        assert_eq!(
            UtcDateTime::from_unix_u64(1_700_000_000),
            UtcDateTime {
                year: 2023,
                month: 11,
                day: 14,
                hour: 22,
                minute: 13,
                second: 20,
            }
        );
        // 2026-12-08 15:30:12Z
        assert_eq!(
            UtcDateTime::from_unix_secs(1_796_743_812),
            UtcDateTime {
                year: 2026,
                month: 12,
                day: 8,
                hour: 15,
                minute: 30,
                second: 12,
            }
        );
        // Pre-1970 negative timestamp: 1969-12-31 23:59:59Z
        assert_eq!(
            UtcDateTime::from_unix_secs(-1),
            UtcDateTime {
                year: 1969,
                month: 12,
                day: 31,
                hour: 23,
                minute: 59,
                second: 59,
            }
        );
    }
}
