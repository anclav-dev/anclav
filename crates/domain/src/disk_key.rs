//! Passphrase for a profile's optional encrypted disk container (macOS AES-256
//! sparsebundle locally, or `gocryptfs` on a server, ADR 0019).
//!
//! Held in memory inside `zeroize::Zeroizing` so it is wiped on drop, never
//! formatted in `Debug`, and kept only in the local secret vault.

use std::fmt;

use rand::Rng;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use thiserror::Error;
use zeroize::Zeroizing;

/// Random bytes drawn for a new container passphrase (256 bits of entropy).
pub const DISK_KEY_BYTES: usize = 32;
/// Maximum accepted passphrase length in ASCII characters.
pub const DISK_KEY_MAX_LEN: usize = 256;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum DiskKeyError {
    #[error("disk encryption key must be 1–{max} ASCII hex or base64 characters")]
    Invalid { max: usize },
}

/// Why an encrypted profile container cannot be created or accessed.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum EncryptionError {
    #[error("local encrypted containers require macOS hdiutil or Linux gocryptfs")]
    LocalUnsupported,
    #[error("server {0:?} does not have gocryptfs and /dev/fuse")]
    ServerNoGocryptfs(String),
    #[error("missing encryption key for profile {0}")]
    MissingKey(String),
    #[error("encrypted container failed: {0}")]
    Container(String),
}

/// Validated container passphrase, zeroized on drop and redacted in `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct DiskKey(Zeroizing<String>);

fn is_valid(s: &str) -> bool {
    (1..=DISK_KEY_MAX_LEN).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=' | b'-' | b'_'))
}

impl DiskKey {
    /// Draws `DISK_KEY_BYTES` random bytes from `rng` and encodes them as 64
    /// lowercase hex characters.
    pub fn generate(rng: &mut impl Rng) -> Self {
        let mut raw = Zeroizing::new([0u8; DISK_KEY_BYTES]);
        rng.fill_bytes(&mut *raw);
        Self::from_bytes(&raw)
    }

    /// Encodes `DISK_KEY_BYTES` caller-supplied random bytes as 64 lowercase hex characters.
    pub fn from_bytes(bytes: &[u8; DISK_KEY_BYTES]) -> Self {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut hex = Zeroizing::new(String::with_capacity(DISK_KEY_BYTES * 2));
        for &b in bytes {
            hex.push(char::from(HEX[usize::from(b >> 4)]));
            hex.push(char::from(HEX[usize::from(b & 0x0f)]));
        }
        Self(hex)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }
}

impl TryFrom<String> for DiskKey {
    type Error = DiskKeyError;

    fn try_from(s: String) -> Result<Self, DiskKeyError> {
        let kept = Zeroizing::new(s);
        if is_valid(&kept) {
            Ok(Self(kept))
        } else {
            Err(DiskKeyError::Invalid {
                max: DISK_KEY_MAX_LEN,
            })
        }
    }
}

impl TryFrom<&str> for DiskKey {
    type Error = DiskKeyError;

    fn try_from(s: &str) -> Result<Self, DiskKeyError> {
        Self::try_from(s.to_owned())
    }
}

impl fmt::Debug for DiskKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DiskKey(***)")
    }
}

impl Serialize for DiskKey {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for DiskKey {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = Zeroizing::new(String::deserialize(deserializer)?);
        if is_valid(&raw) {
            Ok(Self(raw))
        } else {
            Err(serde::de::Error::custom(DiskKeyError::Invalid {
                max: DISK_KEY_MAX_LEN,
            }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    #[test]
    fn generated_keys_are_64_lowercase_hex_chars_and_redacted() {
        let mut rng = StdRng::seed_from_u64(42);
        let first = DiskKey::generate(&mut rng);
        let second = DiskKey::generate(&mut rng);
        assert_eq!(first.as_str().len(), DISK_KEY_BYTES * 2);
        assert!(
            first
                .as_str()
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        );
        assert_ne!(first, second);
        assert_eq!(format!("{first:?}"), "DiskKey(***)");
        assert!(!format!("{first:?}").contains(first.as_str()));
    }

    #[test]
    fn from_bytes_encodes_all_nibbles_and_round_trips_serde() {
        let bytes = [0xab; DISK_KEY_BYTES];
        let key = DiskKey::from_bytes(&bytes);
        assert_eq!(key.as_str(), "ab".repeat(DISK_KEY_BYTES));
        let json = serde_json::to_string(&key).unwrap();
        let parsed: DiskKey = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, key);
    }

    #[test]
    fn rejects_empty_whitespace_newlines_and_overlong_keys() {
        let valid_b64 = "abcDEF0123456789+/=-_";
        assert!(DiskKey::try_from(valid_b64).is_ok());
        for bad in [
            "",
            " ",
            "abc\ndef",
            "abc\rdef",
            "abc\0def",
            "abc def",
            "abc;rm -rf /",
            &"a".repeat(DISK_KEY_MAX_LEN + 1),
        ] {
            assert_eq!(
                DiskKey::try_from(bad),
                Err(DiskKeyError::Invalid {
                    max: DISK_KEY_MAX_LEN
                }),
                "{bad:?}"
            );
            let json = serde_json::to_string(bad).unwrap();
            assert!(serde_json::from_str::<DiskKey>(&json).is_err(), "{bad:?}");
        }
    }
}
