//! Pure-Rust RFC 6238 TOTP (2FA) generator, RFC 4648 Base32 decoder, and
//! `otpauth://totp/` URI parser.
//!
//! Pure domain module: no clock, no I/O, no `unsafe`. Callers pass `unix_secs`.

use zeroize::Zeroizing;

use crate::crypto_primitives::{hmac_sha1, hmac_sha256, hmac_sha512};
use crate::profile_vault::{ProfileVaultError, VAULT_TOTP_MAX};

/// Default TOTP code length (6 digits).
pub const DEFAULT_TOTP_DIGITS: u8 = 6;
/// Default TOTP step window in seconds.
pub const DEFAULT_TOTP_PERIOD: u64 = 30;
/// Minimum accepted TOTP period in seconds.
const MIN_TOTP_PERIOD: u64 = 15;
/// Maximum accepted TOTP period in seconds.
const MAX_TOTP_PERIOD: u64 = 120;
/// Maximum decoded TOTP key size in bytes.
const MAX_SECRET_BYTES: usize = 128;

/// Hash algorithm used for RFC 6238 TOTP HMAC computation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TotpAlgorithm {
    #[default]
    Sha1,
    Sha256,
    Sha512,
}

/// Parsed TOTP parameters ready to generate time-based one-time codes.
#[derive(Clone, PartialEq, Eq)]
pub struct TotpConfig {
    secret: Zeroizing<Vec<u8>>,
    pub algorithm: TotpAlgorithm,
    pub digits: u8,
    pub period: u64,
}

impl std::fmt::Debug for TotpConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TotpConfig")
            .field("algorithm", &self.algorithm)
            .field("digits", &self.digits)
            .field("period", &self.period)
            .finish_non_exhaustive()
    }
}

/// One generated TOTP code with its remaining lifetime in the current step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TotpCode {
    pub code: String,
    pub remaining_secs: u64,
    pub period: u64,
}

/// Parses either a raw Base32 secret (spaces/hyphens/case-insensitive) or an
/// `otpauth://totp/...` URI into a validated [`TotpConfig`].
pub fn parse_totp(raw: &str) -> Result<TotpConfig, ProfileVaultError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > VAULT_TOTP_MAX || trimmed.chars().any(char::is_control) {
        return Err(ProfileVaultError::InvalidTotp);
    }
    if trimmed
        .get(.."otpauth://".len())
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("otpauth://"))
    {
        parse_otpauth_uri(trimmed)
    } else {
        let secret = decode_base32(trimmed)?;
        Ok(TotpConfig {
            secret,
            algorithm: TotpAlgorithm::Sha1,
            digits: DEFAULT_TOTP_DIGITS,
            period: DEFAULT_TOTP_PERIOD,
        })
    }
}

/// Computes the RFC 6238 TOTP code for `config` at `unix_secs`.
pub fn generate_totp(config: &TotpConfig, unix_secs: u64) -> TotpCode {
    let period = config.period.max(1);
    let counter = (unix_secs / period).to_be_bytes();
    let truncated = match config.algorithm {
        TotpAlgorithm::Sha1 => dynamic_truncate(&hmac_sha1(&config.secret, &counter)),
        TotpAlgorithm::Sha256 => dynamic_truncate(&hmac_sha256(&config.secret, &counter)),
        TotpAlgorithm::Sha512 => dynamic_truncate(&hmac_sha512(&config.secret, &counter)),
    };
    let digits = usize::from(if config.digits == 8 {
        8
    } else {
        DEFAULT_TOTP_DIGITS
    });
    let modulo: u32 = if digits == 8 { 100_000_000 } else { 1_000_000 };
    let value = truncated % modulo;
    let code = format!("{value:0digits$}");
    let remaining_secs = period - (unix_secs % period);
    TotpCode {
        code,
        remaining_secs,
        period,
    }
}

fn dynamic_truncate(mac: &[u8]) -> u32 {
    let offset = usize::from(mac[mac.len() - 1] & 0x0f);
    let b0 = u32::from(mac[offset] & 0x7f);
    let b1 = u32::from(mac[offset + 1]);
    let b2 = u32::from(mac[offset + 2]);
    let b3 = u32::from(mac[offset + 3]);
    (b0 << 24) | (b1 << 16) | (b2 << 8) | b3
}

fn parse_otpauth_uri(uri: &str) -> Result<TotpConfig, ProfileVaultError> {
    let rest = uri
        .get("otpauth://".len()..)
        .ok_or(ProfileVaultError::InvalidTotp)?;
    let (kind, after_kind) = rest.split_once('/').ok_or(ProfileVaultError::InvalidTotp)?;
    if !kind.eq_ignore_ascii_case("totp") {
        return Err(ProfileVaultError::InvalidTotp);
    }
    let (_, query_with_fragment) = after_kind.split_once('?').ok_or(ProfileVaultError::InvalidTotp)?;
    let query = query_with_fragment
        .split_once('#')
        .map_or(query_with_fragment, |(q, _)| q);

    let mut secret_raw: Option<Zeroizing<String>> = None;
    let mut algorithm = TotpAlgorithm::Sha1;
    let mut digits = DEFAULT_TOTP_DIGITS;
    let mut period = DEFAULT_TOTP_PERIOD;

    for pair in query.split('&') {
        let Some((key, val)) = pair.split_once('=') else {
            continue;
        };
        let decoded = percent_decode(val)?;
        if key.eq_ignore_ascii_case("secret") {
            secret_raw = Some(decoded);
        } else if key.eq_ignore_ascii_case("algorithm") {
            algorithm = match decoded.to_ascii_uppercase().as_str() {
                "SHA1" | "SHA-1" => TotpAlgorithm::Sha1,
                "SHA256" | "SHA-256" => TotpAlgorithm::Sha256,
                "SHA512" | "SHA-512" => TotpAlgorithm::Sha512,
                _ => return Err(ProfileVaultError::InvalidTotp),
            };
        } else if key.eq_ignore_ascii_case("digits") {
            digits = match decoded.as_str() {
                "6" => 6,
                "8" => 8,
                _ => return Err(ProfileVaultError::InvalidTotp),
            };
        } else if key.eq_ignore_ascii_case("period") {
            let p: u64 = decoded.parse().map_err(|_| ProfileVaultError::InvalidTotp)?;
            if !(MIN_TOTP_PERIOD..=MAX_TOTP_PERIOD).contains(&p) {
                return Err(ProfileVaultError::InvalidTotp);
            }
            period = p;
        }
    }

    let raw_secret = secret_raw.ok_or(ProfileVaultError::InvalidTotp)?;
    let secret = decode_base32(raw_secret.as_str())?;
    Ok(TotpConfig {
        secret,
        algorithm,
        digits,
        period,
    })
}

fn percent_decode(s: &str) -> Result<Zeroizing<String>, ProfileVaultError> {
    let bytes = s.as_bytes();
    let mut out = Zeroizing::new(Vec::with_capacity(bytes.len()));
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err(ProfileVaultError::InvalidTotp);
            }
            let hi = hex_nibble(bytes[i + 1]).ok_or(ProfileVaultError::InvalidTotp)?;
            let lo = hex_nibble(bytes[i + 2]).ok_or(ProfileVaultError::InvalidTotp)?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    match String::from_utf8(std::mem::take(&mut *out)) {
        Ok(text) => Ok(Zeroizing::new(text)),
        Err(err) => {
            let _scrub = Zeroizing::new(err.into_bytes());
            Err(ProfileVaultError::InvalidTotp)
        }
    }
}

const fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Decodes an RFC 4648 Base32 secret (ignoring spaces, hyphens, and trailing `=`).
pub(crate) fn decode_base32(input: &str) -> Result<Zeroizing<Vec<u8>>, ProfileVaultError> {
    let mut out = Zeroizing::new(Vec::new());
    let mut buffer: u32 = 0;
    let mut bits: u32 = 0;
    let mut seen_pad = false;

    for b in input.bytes() {
        if b == b' ' || b == b'-' {
            continue;
        }
        if b == b'=' {
            seen_pad = true;
            continue;
        }
        if seen_pad {
            return Err(ProfileVaultError::InvalidTotp);
        }
        let val = match b {
            b'A'..=b'Z' => u32::from(b - b'A'),
            b'a'..=b'z' => u32::from(b - b'a'),
            b'2'..=b'7' => u32::from(b - b'2' + 26),
            _ => return Err(ProfileVaultError::InvalidTotp),
        };
        buffer = (buffer << 5) | val;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push(((buffer >> bits) & 0xff) as u8);
            if out.len() > MAX_SECRET_BYTES {
                return Err(ProfileVaultError::InvalidTotp);
            }
        }
    }
    if out.is_empty() {
        return Err(ProfileVaultError::InvalidTotp);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rfc_cfg(secret: &[u8], algorithm: TotpAlgorithm) -> TotpConfig {
        TotpConfig {
            secret: Zeroizing::new(secret.to_vec()),
            algorithm,
            digits: 8,
            period: 30,
        }
    }

    #[test]
    fn totp_matches_all_rfc_6238_appendix_b_test_vectors() {
        let s1 = b"12345678901234567890";
        let s256 = b"12345678901234567890123456789012";
        let s512 = b"1234567890123456789012345678901234567890123456789012345678901234";

        let vectors: &[(u64, &str, &str, &str)] = &[
            (59, "94287082", "46119246", "90693936"),
            (1_111_111_109, "07081804", "68084774", "25091201"),
            (1_111_111_111, "14050471", "67062674", "99943326"),
            (1_234_567_890, "89005924", "91819424", "93441116"),
            (2_000_000_000, "69279037", "90698825", "38618901"),
            (20_000_000_000, "65353130", "77737706", "47863826"),
        ];

        for &(ts, exp1, exp256, exp512) in vectors {
            assert_eq!(generate_totp(&rfc_cfg(s1, TotpAlgorithm::Sha1), ts).code, exp1);
            assert_eq!(
                generate_totp(&rfc_cfg(s256, TotpAlgorithm::Sha256), ts).code,
                exp256
            );
            assert_eq!(
                generate_totp(&rfc_cfg(s512, TotpAlgorithm::Sha512), ts).code,
                exp512
            );
        }
    }

    #[test]
    fn parses_base32_and_otpauth_uris_and_rejects_invalid_inputs() {
        let raw = parse_totp("gezd gnbv gy3t qojq gezd gnbv gy3t qojq").unwrap();
        let code = generate_totp(&raw, 59);
        assert_eq!(code.code, "287082");
        assert_eq!(code.remaining_secs, 1);
        assert_eq!(code.period, 30);

        let uri = parse_totp(
            "otpauth://totp/Example:alice@example.com?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&algorithm=SHA256&digits=8&period=30",
        )
        .unwrap();
        assert_eq!(uri.algorithm, TotpAlgorithm::Sha256);
        assert_eq!(uri.digits, 8);
        assert_eq!(uri.period, 30);

        let mixed = parse_totp(
            "OtpAuth://TOTP/Example:alice@example.com?period=60&secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ#ignored-fragment",
        )
        .unwrap();
        assert_eq!(mixed.period, 60);
        assert_eq!(generate_totp(&mixed, 60).code, "287082");

        for bad in [
            "",
            "   ",
            "not-base32!@#",
            "otpauth://hotp/Test?secret=GEZDGNBV",
            "otpauth://totp/Test?digits=7&secret=GEZDGNBV",
            "otpauth://totp/Test?period=5&secret=GEZDGNBV",
            "otpauth://totp/Test?algorithm=MD5&secret=GEZDGNBV",
            "otpauth://totp/Test?issuer=NoSecret",
        ] {
            assert_eq!(parse_totp(bad), Err(ProfileVaultError::InvalidTotp), "{bad}");
        }
    }
}
