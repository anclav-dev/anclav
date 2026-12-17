//! Shared lowercase hex encoding/validation/generation and strict URL
//! percent-decoding helpers.

use percent_encoding::percent_decode_str;
use rand::Rng;
use thiserror::Error;
use zeroize::Zeroizing;

const LOWER_HEX: &[u8; 16] = b"0123456789abcdef";

/// Encodes `bytes` as a lowercase hexadecimal string.
pub fn hex_encode(bytes: &[u8]) -> String {
    hex::encode(bytes)
}

/// True when every byte of `s` is lowercase ASCII hexadecimal (`0-9`, `a-f`).
pub fn is_lower_hex(s: &str) -> bool {
    s.bytes()
        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Draws `len` lowercase hexadecimal digits from `rng`.
pub fn random_hex(rng: &mut impl Rng, len: usize) -> String {
    (0..len)
        .map(|_| char::from(LOWER_HEX[rng.random_range(0..LOWER_HEX.len())]))
        .collect()
}

/// Failure of [`strict_percent_decode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PercentDecodeError {
    #[error("malformed percent-escape")]
    MalformedEscape,
    #[error("decoded bytes are not valid UTF-8")]
    InvalidUtf8,
}

fn validate_percent_escapes(s: &str) -> Result<(), PercentDecodeError> {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let Some(&hi) = bytes.get(i + 1) else {
                return Err(PercentDecodeError::MalformedEscape);
            };
            let Some(&lo) = bytes.get(i + 2) else {
                return Err(PercentDecodeError::MalformedEscape);
            };
            if !hi.is_ascii_hexdigit() || !lo.is_ascii_hexdigit() {
                return Err(PercentDecodeError::MalformedEscape);
            }
            i += 3;
        } else {
            i += 1;
        }
    }
    Ok(())
}

/// Strictly decodes `%HH` escapes in `s` into UTF-8 text.
///
/// Unlike lenient WHATWG percent-decoders, every `%` MUST be followed by two
/// ASCII hex digits (so `%2`, `%zz`, and `%+f` are all rejected).
pub fn strict_percent_decode(s: &str) -> Result<String, PercentDecodeError> {
    validate_percent_escapes(s)?;
    percent_decode_str(s)
        .decode_utf8()
        .map(std::borrow::Cow::into_owned)
        .map_err(|_| PercentDecodeError::InvalidUtf8)
}

/// Like [`strict_percent_decode`], keeping the decoded secret in [`Zeroizing`]
/// memory with zero intermediate reallocations and scrubbing bytes on invalid UTF-8.
pub fn strict_percent_decode_zeroizing(s: &str) -> Result<Zeroizing<String>, PercentDecodeError> {
    validate_percent_escapes(s)?;
    let mut raw = Zeroizing::new(Vec::with_capacity(s.len()));
    raw.extend(percent_decode_str(s));
    match String::from_utf8(std::mem::take(&mut *raw)) {
        Ok(text) => Ok(Zeroizing::new(text)),
        Err(err) => {
            let _scrub = Zeroizing::new(err.into_bytes());
            Err(PercentDecodeError::InvalidUtf8)
        }
    }
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    #[test]
    fn hex_helpers_encode_validate_and_generate() {
        assert_eq!(hex_encode(&[]), "");
        assert_eq!(hex_encode(&[0x00, 0x0a, 0xff]), "000aff");
        assert!(is_lower_hex("0123456789abcdef"));
        assert!(!is_lower_hex("0123456789ABCDEF"));
        assert!(!is_lower_hex("0123g"));

        let mut rng = StdRng::seed_from_u64(99);
        let id = random_hex(&mut rng, 16);
        assert_eq!(id.len(), 16);
        assert!(is_lower_hex(&id));
    }

    #[test]
    fn strict_percent_decode_rejects_malformed_and_plus_hex_escapes() {
        assert_eq!(strict_percent_decode("plain").unwrap(), "plain");
        assert_eq!(strict_percent_decode("u%40x%3Ay").unwrap(), "u@x:y");
        assert_eq!(
            strict_percent_decode("%D0%BF%D1%80%D0%B8%D0%B2%D0%B5%D1%82").unwrap(),
            "привет"
        );
        for bad in ["%2", "%", "%zz", "%+f", "%+a", "%-1", "a%2g", "%f%"] {
            assert_eq!(
                strict_percent_decode(bad),
                Err(PercentDecodeError::MalformedEscape),
                "{bad}"
            );
            assert_eq!(
                strict_percent_decode_zeroizing(bad),
                Err(PercentDecodeError::MalformedEscape),
                "{bad}"
            );
        }
        assert_eq!(strict_percent_decode("%FF"), Err(PercentDecodeError::InvalidUtf8));
        assert_eq!(
            strict_percent_decode_zeroizing("%FF"),
            Err(PercentDecodeError::InvalidUtf8)
        );
    }
}
