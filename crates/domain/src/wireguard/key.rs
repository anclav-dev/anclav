//! WireGuard keys: 32 bytes, written as base64 like `wg` shows them.

use std::fmt;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

use super::WireGuardError;

/// A 32-byte WireGuard key, stored as base64 like `wg` shows it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct WgKey([u8; 32]);

const KEY_BASE64_LEN: usize = 44;

impl WgKey {
    pub fn bytes(&self) -> [u8; 32] {
        self.0
    }

    pub(super) fn parse(s: &str) -> Option<Self> {
        let s = s.trim();
        if s.len() != KEY_BASE64_LEN || !s.ends_with('=') {
            return None;
        }
        let decoded = STANDARD.decode(s).ok()?;
        Some(Self(decoded.try_into().ok()?))
    }
}

impl fmt::Display for WgKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&STANDARD.encode(self.0))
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

impl Zeroize for WgKey {
    fn zeroize(&mut self) {
        self.0.zeroize();
    }
}

impl Drop for WgKey {
    fn drop(&mut self) {
        self.zeroize();
    }
}

impl ZeroizeOnDrop for WgKey {}

#[cfg(test)]
mod tests {
    use super::*;

    const PRIVATE: &str = "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=";

    #[test]
    fn keys_round_trip_and_reject_garbage() {
        fn wiped_on_drop<T: ZeroizeOnDrop>(_: &T) {}
        let k = WgKey::parse(PRIVATE).unwrap();
        wiped_on_drop(&k);
        assert_eq!(k.to_string(), PRIVATE);
        assert!(WgKey::parse("yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBm").is_none());
        assert!(WgKey::parse("yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBm!=").is_none());
        let json = serde_json::to_string(&k).unwrap();
        assert_eq!(serde_json::from_str::<WgKey>(&json).unwrap(), k);
        assert_eq!(format!("{k:?}"), "WgKey(***)");
    }
}
