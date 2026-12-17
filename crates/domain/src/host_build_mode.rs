//! Execution mode for the opt-in host build bridge (`vsock:7003`, ADR 0030).

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Execution mode for the opt-in host build bridge on a local profile.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HostBuildMode {
    /// Disabled (default on all new profiles).
    #[default]
    Off,
    /// Offline Seatbelt sandbox, APFS copy-on-write project snapshot, and SHA-256 script approval.
    Restricted,
    /// Direct host execution in the synced project folder (Xcode, Simulator, `open`).
    Full,
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error("invalid host build mode {0:?} (expected off, restricted, or full)")]
pub struct HostBuildModeError(pub String);

impl HostBuildMode {
    /// Returns `true` when the host build bridge is disabled.
    pub const fn is_off(&self) -> bool {
        matches!(self, Self::Off)
    }

    /// Returns `true` when the host build bridge is active (`Restricted` or `Full`).
    pub const fn is_enabled(self) -> bool {
        !self.is_off()
    }

    /// Whether this mode lets a build do less than `than` (off < Safe < Unrestricted).
    pub const fn is_stricter_than(self, than: Self) -> bool {
        const fn reach(mode: HostBuildMode) -> u8 {
            match mode {
                HostBuildMode::Off => 0,
                HostBuildMode::Restricted => 1,
                HostBuildMode::Full => 2,
            }
        }
        reach(self) < reach(than)
    }

    /// Returns the canonical lowercase string for this mode.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Restricted => "restricted",
            Self::Full => "full",
        }
    }
}

impl fmt::Display for HostBuildMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl TryFrom<&str> for HostBuildMode {
    type Error = HostBuildModeError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        match value {
            "off" => Ok(Self::Off),
            "restricted" => Ok(Self::Restricted),
            "full" => Ok(Self::Full),
            other => Err(HostBuildModeError(other.to_owned())),
        }
    }
}

impl FromStr for HostBuildMode {
    type Err = HostBuildModeError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::try_from(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_build_mode_parses_formats_and_round_trips() {
        assert_eq!(HostBuildMode::default(), HostBuildMode::Off);
        assert!(HostBuildMode::Off.is_off());
        assert!(!HostBuildMode::Off.is_enabled());
        assert!(HostBuildMode::Restricted.is_enabled());
        assert!(HostBuildMode::Full.is_enabled());

        for (raw, mode) in [
            ("off", HostBuildMode::Off),
            ("restricted", HostBuildMode::Restricted),
            ("full", HostBuildMode::Full),
        ] {
            assert_eq!(HostBuildMode::try_from(raw), Ok(mode));
            assert_eq!(raw.parse::<HostBuildMode>(), Ok(mode));
            assert_eq!(mode.to_string(), raw);
            let encoded = serde_json::to_string(&mode).unwrap();
            assert_eq!(encoded, format!("\"{raw}\""));
            let decoded: HostBuildMode = serde_json::from_str(&encoded).unwrap();
            assert_eq!(decoded, mode);
        }

        assert!(HostBuildMode::try_from("sandbox").is_err());
        assert!(HostBuildMode::try_from("").is_err());
    }
}
