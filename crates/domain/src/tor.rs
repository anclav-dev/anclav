//! Embedded Tor exit configuration, bridge line validation, and `.onion` v3
//! hostname checks. Pure domain logic: no I/O or network calls.

use std::net::SocketAddr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Maximum number of Tor bridge lines stored on a profile.
pub const TOR_BRIDGES_MAX: usize = 16;
/// Maximum byte length of a single Tor bridge line.
pub const TOR_BRIDGE_LINE_MAX: usize = 512;
/// Exact base32 label length of a Tor v3 onion service address (35 bytes = 56 base32 chars).
pub const ONION_V3_LABEL_LEN: usize = 56;
/// Maximum DNS hostname length (RFC 1035).
const DNS_NAME_MAX: usize = 253;
/// Maximum DNS label length (RFC 1035).
const DNS_LABEL_MAX: usize = 63;

/// Supported pluggable transport names accepted in Tor bridge lines.
pub const TOR_BRIDGE_TRANSPORTS: &[&str] = &["obfs4", "snowflake", "webtunnel"];

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum TorError {
    #[error("at most {max} Tor bridge lines are allowed")]
    TooManyBridges { max: usize },
    #[error("Tor bridge line must not be empty")]
    BridgeEmpty,
    #[error("Tor bridge line must be at most {max} bytes")]
    BridgeTooLong { max: usize },
    #[error("Tor bridge line must not contain control characters or newlines")]
    BridgeControlChars,
    #[error("invalid Tor bridge line (expected obfs4, snowflake, webtunnel, or IP:port bridge)")]
    BridgeInvalid,
}

/// Configuration for a profile's embedded Tor exit (`arti-client`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawTorConfig")]
pub struct TorConfig {
    /// Optional validated Tor bridge lines (`Bridge obfs4 ...`, `obfs4 ...`,
    /// `snowflake ...`, `webtunnel ...`). Empty means direct Tor guards.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bridges: Vec<String>,
}

#[derive(Deserialize)]
struct RawTorConfig {
    #[serde(default)]
    bridges: Vec<String>,
}

impl TryFrom<RawTorConfig> for TorConfig {
    type Error = TorError;

    fn try_from(raw: RawTorConfig) -> Result<Self, Self::Error> {
        Self::new(raw.bridges)
    }
}

impl TorConfig {
    /// Builds a validated `TorConfig` from individual bridge lines.
    pub fn new(bridges: Vec<String>) -> Result<Self, TorError> {
        if bridges.len() > TOR_BRIDGES_MAX {
            return Err(TorError::TooManyBridges { max: TOR_BRIDGES_MAX });
        }
        let mut normalized = Vec::with_capacity(bridges.len());
        for line in bridges {
            normalized.push(validate_bridge_line(&line)?);
        }
        Ok(Self { bridges: normalized })
    }

    /// Parses multi-line bridge text (ignoring blank lines and `#` comments).
    pub fn from_bridges_text(text: &str) -> Result<Self, TorError> {
        let mut lines = Vec::new();
        for raw in text.lines() {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            lines.push(trimmed.to_owned());
        }
        Self::new(lines)
    }

    /// Re-validates all bridge lines and bounds.
    pub fn validate(&self) -> Result<(), TorError> {
        if self.bridges.len() > TOR_BRIDGES_MAX {
            return Err(TorError::TooManyBridges { max: TOR_BRIDGES_MAX });
        }
        for line in &self.bridges {
            let _ = validate_bridge_line(line)?;
        }
        Ok(())
    }
}

/// Validates one Tor bridge line and returns its trimmed form.
pub fn validate_bridge_line(raw: &str) -> Result<String, TorError> {
    if raw.chars().any(char::is_control) {
        return Err(TorError::BridgeControlChars);
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(TorError::BridgeEmpty);
    }
    if trimmed.len() > TOR_BRIDGE_LINE_MAX {
        return Err(TorError::BridgeTooLong {
            max: TOR_BRIDGE_LINE_MAX,
        });
    }
    if !trimmed.is_ascii() {
        return Err(TorError::BridgeInvalid);
    }
    let mut parts = trimmed.split_whitespace();
    let Some(first) = parts.next() else {
        return Err(TorError::BridgeEmpty);
    };
    let head = if first.eq_ignore_ascii_case("bridge") {
        let Some(next) = parts.next() else {
            return Err(TorError::BridgeInvalid);
        };
        next
    } else {
        first
    };
    if TOR_BRIDGE_TRANSPORTS.contains(&head) {
        let Some(addr) = parts.next() else {
            return Err(TorError::BridgeInvalid);
        };
        if addr.parse::<SocketAddr>().is_err() {
            return Err(TorError::BridgeInvalid);
        }
        return Ok(trimmed.to_owned());
    }
    // Vanilla bridge without a pluggable transport: `<ip>:<port> [fingerprint]`.
    if head.parse::<SocketAddr>().is_ok() {
        return Ok(trimmed.to_owned());
    }
    Err(TorError::BridgeInvalid)
}

/// True when `name` is in the `.onion` namespace (case-insensitive, trailing dot ignored).
pub fn is_onion_host(name: &str) -> bool {
    let trimmed = name.trim_end_matches('.');
    trimmed.eq_ignore_ascii_case("onion")
        || trimmed
            .rsplit_once('.')
            .is_some_and(|(_, tld)| tld.eq_ignore_ascii_case("onion"))
}

/// True when `name` is a valid Tor v3 `.onion` hostname (56-char base32 address
/// plus optional subdomains like `sub.<56chars>.onion`). Lowercase ASCII, no
/// trailing dot.
pub fn is_valid_onion_v3(name: &str) -> bool {
    if !(1..=DNS_NAME_MAX).contains(&name.len()) {
        return false;
    }
    let labels: Vec<&str> = name.split('.').collect();
    if labels.len() < 2 {
        return false;
    }
    let Some((tld, rest)) = labels.split_last() else {
        return false;
    };
    if *tld != "onion" {
        return false;
    }
    let Some((onion_label, subdomains)) = rest.split_last() else {
        return false;
    };
    if onion_label.len() != ONION_V3_LABEL_LEN
        || !onion_label
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'2'..=b'7'))
    {
        return false;
    }
    subdomains.iter().all(|label| {
        (1..=DNS_LABEL_MAX).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID_V3: &str = "duckduckgogg42xjoc72x3sjasowoarfbgcmvfimaftt6twagswzczad.onion";

    #[test]
    fn valid_bridge_lines_are_accepted() {
        let lines = vec![
            "Bridge obfs4 192.0.2.1:443 0123456789ABCDEF0123456789ABCDEF01234567 cert=abcd iat-mode=0"
                .to_owned(),
            "obfs4 [2001:db8::1]:443 0123456789ABCDEF0123456789ABCDEF01234567 cert=abcd iat-mode=0"
                .to_owned(),
            "snowflake 192.0.2.3:80 2B280B23E1107BB62ABFC40DDCC8824814F80A72".to_owned(),
            "webtunnel [2001:db8::2]:443 0123456789ABCDEF0123456789ABCDEF01234567 url=https://example.com/secret"
                .to_owned(),
            "192.0.2.9:9001 0123456789ABCDEF0123456789ABCDEF01234567".to_owned(),
        ];
        let cfg = TorConfig::new(lines.clone()).unwrap();
        assert_eq!(cfg.bridges, lines);
        assert_eq!(cfg.validate(), Ok(()));
    }

    #[test]
    fn invalid_bridge_lines_and_bounds_are_rejected() {
        assert_eq!(validate_bridge_line(""), Err(TorError::BridgeEmpty));
        assert_eq!(validate_bridge_line("   "), Err(TorError::BridgeEmpty));
        assert_eq!(
            validate_bridge_line("obfs4 192.0.2.1:443\nextra"),
            Err(TorError::BridgeControlChars)
        );
        assert_eq!(
            validate_bridge_line("obfs4 192.0.2.1:443\tfoo"),
            Err(TorError::BridgeControlChars)
        );
        let too_long = format!("obfs4 192.0.2.1:443 {}", "a".repeat(TOR_BRIDGE_LINE_MAX));
        assert_eq!(
            validate_bridge_line(&too_long),
            Err(TorError::BridgeTooLong {
                max: TOR_BRIDGE_LINE_MAX
            })
        );
        for bad in [
            "Bridge",
            "obfs4",
            "obfs4 not-an-ip",
            "unknown 192.0.2.1:443",
            "socks5://127.0.0.1:9050",
        ] {
            assert_eq!(validate_bridge_line(bad), Err(TorError::BridgeInvalid), "{bad}");
        }
        let many = vec!["obfs4 192.0.2.1:443".to_owned(); TOR_BRIDGES_MAX + 1];
        assert_eq!(
            TorConfig::new(many),
            Err(TorError::TooManyBridges { max: TOR_BRIDGES_MAX })
        );
    }

    #[test]
    fn bridges_text_skips_blank_lines_and_comments() {
        let text = "\n# My bridges\n  obfs4 192.0.2.1:443 cert=abc  \n\nBridge snowflake 192.0.2.3:80\n";
        let cfg = TorConfig::from_bridges_text(text).unwrap();
        assert_eq!(cfg.bridges.len(), 2);
        assert_eq!(cfg.bridges[0], "obfs4 192.0.2.1:443 cert=abc");
    }

    #[test]
    fn tor_config_serde_is_compact_and_validates_on_load() {
        let empty = TorConfig::default();
        let json = serde_json::to_string(&empty).unwrap();
        assert_eq!(json, "{}");
        assert_eq!(serde_json::from_str::<TorConfig>(&json).unwrap(), empty);
        let bad = r#"{"bridges":["not a bridge"]}"#;
        assert!(serde_json::from_str::<TorConfig>(bad).is_err());
    }

    #[test]
    fn onion_v3_and_subdomains_validate_strictly() {
        assert!(is_onion_host(VALID_V3));
        assert!(is_onion_host("foo.ONION."));
        assert!(is_onion_host("onion"));
        assert!(!is_onion_host("onion.com"));

        assert!(is_valid_onion_v3(VALID_V3));
        assert!(is_valid_onion_v3(&format!("www.{VALID_V3}")));
        assert!(is_valid_onion_v3(&format!("a.b-1.{VALID_V3}")));

        for bad in [
            "onion",
            "example.onion",
            // v2 16-char onion (deprecated/invalid)
            "3g2upl4pq6kufc4m.onion",
            // 56 chars but contains invalid base32 digit '1' or '0' or '8'
            "1uckduckgogg42xjoc72x3sjasowoarfbgcmvfimaftt6twagswzczad.onion",
            "0uckduckgogg42xjoc72x3sjasowoarfbgcmvfimaftt6twagswzczad.onion",
            "8uckduckgogg42xjoc72x3sjasowoarfbgcmvfimaftt6twagswzczad.onion",
            // uppercase
            "DUCKDUCKGOGG42XJOC72X3SJASOWOARFBGCMVFIMAFTT6TWAGSWZCZAD.onion",
            // bad subdomain
            &format!("-bad.{VALID_V3}"),
            &format!("bad..{VALID_V3}"),
        ] {
            assert!(!is_valid_onion_v3(bad), "{bad}");
        }
    }
}
