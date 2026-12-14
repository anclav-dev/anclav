//! Fail-closed exit IP / country pinning: pauses the machine's network if the
//! observed exit address or ISO-2 country changes unexpectedly mid-session.

use std::net::IpAddr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Which attribute an exit pin locks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PinMode {
    Ip,
    Country,
}

/// Optional fail-closed lock on the observed exit IP or country.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "kebab-case")]
pub enum ExitPin {
    #[default]
    Off,
    /// Pause network if the observed exit IP changes from the pinned value.
    Ip {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expected: Option<String>,
    },
    /// Pause network if the observed exit ISO-2 country changes from the pinned value.
    Country {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expected: Option<String>,
    },
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ExitPinError {
    #[error("pinned IP must be a valid IPv4 or IPv6 address")]
    InvalidIp,
    #[error("pinned country must be a two-letter ISO 3166 country code")]
    InvalidCountry,
}

/// Reported when the observed exit IP or country does not match the active [`ExitPin`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinMismatch {
    pub mode: PinMode,
    pub expected: String,
    pub observed: String,
}

impl ExitPin {
    pub const fn is_off(&self) -> bool {
        matches!(self, Self::Off)
    }

    /// The pinned IP or country code when explicitly fixed; `None` when off or
    /// locking on first verified observation.
    pub fn expected(&self) -> Option<&str> {
        match self {
            Self::Off => None,
            Self::Ip { expected } | Self::Country { expected } => expected.as_deref(),
        }
    }

    /// Trims, normalizes and validates the pin (`""` becomes `None`; country
    /// codes become uppercase ISO 3166 alpha-2; `"XX"` is rejected).
    pub fn normalized(self) -> Result<Self, ExitPinError> {
        match self {
            Self::Off => Ok(Self::Off),
            Self::Ip { expected } => {
                let expected = match expected.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    None => None,
                    Some(raw) => {
                        let ip: IpAddr = raw.parse().map_err(|_| ExitPinError::InvalidIp)?;
                        Some(ip.to_string())
                    }
                };
                Ok(Self::Ip { expected })
            }
            Self::Country { expected } => {
                let expected = match expected.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    None => None,
                    Some(raw) => {
                        if raw.len() != 2 || !raw.bytes().all(|b| b.is_ascii_alphabetic()) {
                            return Err(ExitPinError::InvalidCountry);
                        }
                        let upper = raw.to_ascii_uppercase();
                        if upper == "XX" {
                            return Err(ExitPinError::InvalidCountry);
                        }
                        Some(upper)
                    }
                };
                Ok(Self::Country { expected })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_pin_round_trips_in_kebab_case_json() {
        let cases = [
            (ExitPin::Off, r#"{"mode":"off"}"#),
            (ExitPin::Ip { expected: None }, r#"{"mode":"ip"}"#),
            (
                ExitPin::Ip {
                    expected: Some("203.0.113.7".into()),
                },
                r#"{"mode":"ip","expected":"203.0.113.7"}"#,
            ),
            (ExitPin::Country { expected: None }, r#"{"mode":"country"}"#),
            (
                ExitPin::Country {
                    expected: Some("NL".into()),
                },
                r#"{"mode":"country","expected":"NL"}"#,
            ),
        ];
        for (pin, json) in cases {
            assert_eq!(serde_json::to_string(&pin).unwrap(), json);
            assert_eq!(serde_json::from_str::<ExitPin>(json).unwrap(), pin);
        }
    }

    #[test]
    fn exit_pin_validates_and_normalizes_values() {
        assert_eq!(
            ExitPin::Country {
                expected: Some(" nl ".into())
            }
            .normalized(),
            Ok(ExitPin::Country {
                expected: Some("NL".into())
            })
        );
        assert_eq!(
            ExitPin::Ip {
                expected: Some(" 2001:0db8::1 ".into())
            }
            .normalized(),
            Ok(ExitPin::Ip {
                expected: Some("2001:db8::1".into())
            })
        );
        assert_eq!(
            ExitPin::Ip {
                expected: Some("   ".into())
            }
            .normalized(),
            Ok(ExitPin::Ip { expected: None })
        );
        assert_eq!(
            ExitPin::Ip {
                expected: Some("not-an-ip".into())
            }
            .normalized(),
            Err(ExitPinError::InvalidIp)
        );
        for bad in ["X", "USA", "12", "XX", "xx"] {
            assert_eq!(
                ExitPin::Country {
                    expected: Some(bad.into())
                }
                .normalized(),
                Err(ExitPinError::InvalidCountry),
                "{bad}"
            );
        }
    }
}
