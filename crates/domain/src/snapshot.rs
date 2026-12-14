//! APFS Copy-on-Write disk snapshot metadata, validated identifiers, and names.
//!
//! Pure domain types: no filesystem I/O, clocks, or global randomness.

use std::fmt;

use rand::Rng;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Maximum length in bytes of a validated [`SnapshotId`].
pub const SNAPSHOT_ID_MAX_LEN: usize = 64;
/// Maximum length in Unicode scalar values of a snapshot's display name.
pub const SNAPSHOT_NAME_MAX_LEN: usize = 80;
/// Maximum number of snapshots kept per local profile.
pub const SNAPSHOTS_MAX_PER_PROFILE: usize = 20;
/// Random hex suffix length for generated snapshot identifiers.
const GENERATED_SUFFIX_HEX_LEN: usize = 8;
/// Seconds in one UTC calendar day.
const SECS_PER_DAY: u64 = 86_400;
/// Seconds in one hour.
const SECS_PER_HOUR: u64 = 3_600;
/// Seconds in one minute.
const SECS_PER_MIN: u64 = 60;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SnapshotError {
    #[error("snapshot identifier must be 1–{max} lowercase ASCII letters, digits, '-' or '_'")]
    InvalidId { max: usize },
    #[error("snapshot name cannot be empty")]
    EmptyName,
    #[error("snapshot name is at most {max} characters")]
    NameTooLong { max: usize },
    #[error("snapshot name cannot hold control characters")]
    ControlChars,
    #[error("at most {max} snapshots are allowed per profile")]
    TooMany { max: usize },
    #[error("snapshot {0} not found")]
    NotFound(SnapshotId),
    #[error("start the machine once to initialize its disk before creating a snapshot")]
    NoDisk,
    #[error("snapshot encryption state does not match the profile")]
    EncryptionMismatch,
    #[error("encrypted container is currently mounted; detach it first")]
    ContainerMounted,
    #[error("snapshots are only supported for local profiles")]
    LocalOnly,
}

/// Validated snapshot directory slug: `1..=64` ASCII `[a-z0-9_-]` characters.
/// Never contains path separators, dots, whitespace, or control bytes.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SnapshotId(String);

impl SnapshotId {
    /// Generates a unique timestamp-prefixed ASCII snapshot identifier.
    pub fn generate(created_at_secs: u64, rng: &mut impl Rng) -> Self {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut suffix = String::with_capacity(GENERATED_SUFFIX_HEX_LEN);
        for _ in 0..GENERATED_SUFFIX_HEX_LEN {
            suffix.push(char::from(HEX[rng.random_range(0..HEX.len())]));
        }
        Self(format!("s-{created_at_secs}-{suffix}"))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for SnapshotId {
    type Error = SnapshotError;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        let valid_chars = raw
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_');
        if !raw.is_empty() && raw.len() <= SNAPSHOT_ID_MAX_LEN && valid_chars {
            Ok(Self(raw))
        } else {
            Err(SnapshotError::InvalidId {
                max: SNAPSHOT_ID_MAX_LEN,
            })
        }
    }
}

impl TryFrom<&str> for SnapshotId {
    type Error = SnapshotError;

    fn try_from(raw: &str) -> Result<Self, Self::Error> {
        Self::try_from(raw.to_owned())
    }
}

impl From<SnapshotId> for String {
    fn from(id: SnapshotId) -> Self {
        id.0
    }
}

impl fmt::Display for SnapshotId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Trims and validates a human-readable snapshot label (`1..=80` chars, no control chars).
pub fn validate_snapshot_name(raw: &str) -> Result<String, SnapshotError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(SnapshotError::EmptyName);
    }
    if trimmed.chars().count() > SNAPSHOT_NAME_MAX_LEN {
        return Err(SnapshotError::NameTooLong {
            max: SNAPSHOT_NAME_MAX_LEN,
        });
    }
    if trimmed.chars().any(char::is_control) {
        return Err(SnapshotError::ControlChars);
    }
    Ok(trimmed.to_owned())
}

/// Produces a clean UTC timestamp label when the caller omits an explicit snapshot name.
#[must_use]
pub fn default_snapshot_name(unix_secs: u64) -> String {
    let days = (unix_secs / SECS_PER_DAY).cast_signed();
    let rem = unix_secs % SECS_PER_DAY;
    let hour = rem / SECS_PER_HOUR;
    let minute = (rem % SECS_PER_HOUR) / SECS_PER_MIN;
    let (year, month, day) = civil_from_days(days);
    format!("Snapshot {year:04}-{month:02}-{day:02} {hour:02}:{minute:02}")
}

/// Converts days since 1970-01-01 to `(year, month, day)` in the proleptic Gregorian calendar
/// (Howard Hinnant's civil-from-days algorithm).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097).cast_unsigned();
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe.cast_signed() + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (year, u32::try_from(m).unwrap_or(1), u32::try_from(d).unwrap_or(1))
}

/// Persisted metadata for a single local profile disk snapshot (`meta.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotMeta {
    pub id: SnapshotId,
    pub name: String,
    pub created_at_secs: u64,
    pub encrypted: bool,
    pub size_bytes: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    #[test]
    fn generated_snapshot_ids_are_valid_and_unique() {
        let mut rng = StdRng::seed_from_u64(7);
        let a = SnapshotId::generate(1_760_000_000, &mut rng);
        let b = SnapshotId::generate(1_760_000_000, &mut rng);
        assert_ne!(a, b);
        assert!(a.as_str().starts_with("s-1760000000-"));
        assert_eq!(SnapshotId::try_from(a.as_str()), Ok(a));
    }

    #[test]
    fn snapshot_id_rejects_traversal_dots_uppercase_and_oversized() {
        for bad in [
            "",
            ".",
            "..",
            "../other",
            "a/b",
            "a\\b",
            ".hidden",
            "Upper",
            "has space",
            "null\0byte",
            &"a".repeat(SNAPSHOT_ID_MAX_LEN + 1),
        ] {
            assert_eq!(
                SnapshotId::try_from(bad),
                Err(SnapshotError::InvalidId {
                    max: SNAPSHOT_ID_MAX_LEN
                }),
                "expected invalid snapshot id for {bad:?}"
            );
        }
        assert!(SnapshotId::try_from("a".repeat(SNAPSHOT_ID_MAX_LEN)).is_ok());
        assert!(SnapshotId::try_from("snap_01-ok").is_ok());
    }

    #[test]
    fn snapshot_name_trims_and_rejects_empty_too_long_and_control() {
        assert_eq!(
            validate_snapshot_name("  Before agent refactor  ").unwrap(),
            "Before agent refactor"
        );
        assert_eq!(validate_snapshot_name("   "), Err(SnapshotError::EmptyName));
        assert_eq!(
            validate_snapshot_name("line1\nline2"),
            Err(SnapshotError::ControlChars)
        );
        assert_eq!(
            validate_snapshot_name(&"ж".repeat(SNAPSHOT_NAME_MAX_LEN))
                .unwrap()
                .chars()
                .count(),
            SNAPSHOT_NAME_MAX_LEN
        );
        assert_eq!(
            validate_snapshot_name(&"ж".repeat(SNAPSHOT_NAME_MAX_LEN + 1)),
            Err(SnapshotError::NameTooLong {
                max: SNAPSHOT_NAME_MAX_LEN
            })
        );
    }

    #[test]
    fn default_name_formats_known_utc_timestamps() {
        assert_eq!(default_snapshot_name(0), "Snapshot 1970-01-01 00:00");
        assert_eq!(default_snapshot_name(1_765_609_500), "Snapshot 2025-12-13 07:05");
    }

    #[test]
    fn snapshot_meta_serde_validates_id() {
        let meta = SnapshotMeta {
            id: SnapshotId::try_from("s-1700000000-deadbeef").unwrap(),
            name: "Clean base".into(),
            created_at_secs: 1_700_000_000,
            encrypted: true,
            size_bytes: 4096,
        };
        let raw = serde_json::to_string(&meta).unwrap();
        let parsed: SnapshotMeta = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed, meta);

        let traversal =
            r#"{"id":"../escape","name":"x","created_at_secs":1,"encrypted":false,"size_bytes":0}"#;
        assert!(serde_json::from_str::<SnapshotMeta>(traversal).is_err());
    }
}
