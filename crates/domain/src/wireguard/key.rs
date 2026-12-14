//! WireGuard keys: 32 bytes, written as base64 like `wg` shows them.

use std::fmt;

use serde::{Deserialize, Serialize};

use super::WireGuardError;

/// A 32-byte WireGuard key, stored as base64 like `wg` shows it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct WgKey([u8; 32]);

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const KEY_BASE64_LEN: usize = 44;

impl WgKey {
    pub fn bytes(&self) -> [u8; 32] {
        self.0
    }

    pub(super) fn parse(s: &str) -> Option<Self> {
        let s = s.trim().as_bytes();
        if s.len() != KEY_BASE64_LEN || s[43] != b'=' {
            return None;
        }
        let mut bits: u32 = 0;
        let mut nbits = 0;
        let mut out = Vec::with_capacity(33);
        for &c in &s[..43] {
            let v = u32::try_from(BASE64.iter().position(|&b| b == c)?).ok()?;
            bits = (bits << 6) | v;
            nbits += 6;
            if nbits >= 8 {
                nbits -= 8;
                out.push(u8::try_from((bits >> nbits) & 0xFF).ok()?);
            }
        }
        // 43 characters carry 258 bits: 32 bytes and two zero bits.
        if bits & ((1 << nbits) - 1) != 0 {
            return None;
        }
        Some(Self(out.try_into().ok()?))
    }
}

impl fmt::Display for WgKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = String::with_capacity(KEY_BASE64_LEN);
        for chunk in self.0.chunks(3) {
            let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
            let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
            for i in 0..4 {
                if i <= chunk.len() {
                    out.push(char::from(BASE64[((n >> (18 - 6 * i)) & 63) as usize]));
                } else {
                    out.push('=');
                }
            }
        }
        f.write_str(&out)
    }
}

impl fmt::Debug for WgKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("WgKey(***)")
    }
}

impl TryFrom<String> for WgKey {
    type Error = WireGuardError;
    fn try_from(s: String) -> Result<Self, WireGuardError> {
        Self::parse(&s).ok_or(WireGuardError::Key("key"))
    }
}

impl From<WgKey> for String {
    fn from(k: WgKey) -> Self {
        k.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRIVATE: &str = "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=";

    #[test]
    fn keys_round_trip_and_reject_garbage() {
        let k = WgKey::parse(PRIVATE).unwrap();
        assert_eq!(k.to_string(), PRIVATE);
        assert!(WgKey::parse("yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBm").is_none());
        assert!(WgKey::parse("yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBm!=").is_none());
        let json = serde_json::to_string(&k).unwrap();
        assert_eq!(serde_json::from_str::<WgKey>(&json).unwrap(), k);
        assert_eq!(format!("{k:?}"), "WgKey(***)");
    }
}
