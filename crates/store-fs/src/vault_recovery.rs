//! Deterministic, typo-resistant Crockford Base32 recovery key encoding and
//! restore for `vault.enc`'s 32-byte master key.
//!
//! Format: `ANCL-XXXXX-XXXXX-...` (11 groups of 5 characters = 55 Crockford
//! Base32 symbols encoding `master_key (32B) || sha256(master_key)[0..2] (2B)`
//! = 272 bits, right-padded with 3 zero bits to 275 bits).

use std::fs;
use std::io;

use anclav_app::AdapterError;
use sha2::{Digest, Sha256};
use thiserror::Error;
use zeroize::Zeroizing;

use crate::json;
use crate::local_vault::LocalVault;
use crate::opened_store::Store;
use crate::vault_choice::Vault;
use crate::vault_crypto::{MASTER_KEY_LEN, MasterKey, VaultError, decrypt_blob, master_account};

type PortResult<T> = Result<T, AdapterError>;

/// Human-readable prefix identifying an Anclav vault recovery key.
const RECOVERY_PREFIX: &str = "ANCL";
/// Unambiguous Crockford Base32 alphabet (excludes `I`, `L`, `O`, `U`).
const CROCKFORD_ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// Number of leading SHA-256 checksum bytes appended to the 32-byte master key.
const CHECKSUM_LEN: usize = 2;
/// Unencoded payload length: 32-byte master key + 2-byte checksum (272 bits).
const RAW_PAYLOAD_LEN: usize = MASTER_KEY_LEN + CHECKSUM_LEN;
/// Number of 5-bit Crockford Base32 symbols required for 272 bits (`ceil(272 / 5)`).
const ENCODED_PAYLOAD_LEN: usize = 55;
/// Trailing zero padding bits in the final 5-bit symbol (`55 * 5 - 272 = 3`).
const TRAILING_ZERO_BITS: u32 = 3;
/// Number of Crockford symbols per hyphen-separated group.
const GROUP_LEN: usize = 5;
/// Number of 5-character groups (`55 / 5 = 11`).
const GROUP_COUNT: usize = ENCODED_PAYLOAD_LEN / GROUP_LEN;
/// Formatted length: `"ANCL"` + 11 * `"-XXXXX"`.
const FORMATTED_LEN: usize = RECOVERY_PREFIX.len() + GROUP_COUNT * (1 + GROUP_LEN);
/// Bit mask for 5-bit Base32 symbols.
const FIVE_BIT_MASK: u32 = 0x1f;
/// Bit mask verifying the 3 trailing padding bits are zero.
const TRAILING_PAD_MASK: u32 = (1 << TRAILING_ZERO_BITS) - 1;

/// Typed failures when decoding or applying a `vault.enc` recovery key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum RecoveryKeyError {
    #[error("invalid recovery key format")]
    InvalidFormat,
    #[error("invalid recovery key checksum (check for typos)")]
    InvalidChecksum,
    #[error("This recovery key does not match this data directory’s vault.enc")]
    VaultMismatch,
    #[error("recovery keys are only available when using the local encrypted vault")]
    UnsupportedStore,
}

fn decode_crockford_symbol(byte: u8) -> Result<u8, RecoveryKeyError> {
    match byte {
        b'0' | b'O' => Ok(0),
        b'1' | b'I' | b'L' => Ok(1),
        b'2'..=b'9' => Ok(byte - b'0'),
        b'A'..=b'H' => Ok(10 + (byte - b'A')),
        b'J'..=b'K' => Ok(18 + (byte - b'J')),
        b'M'..=b'N' => Ok(20 + (byte - b'M')),
        b'P'..=b'T' => Ok(22 + (byte - b'P')),
        b'V'..=b'Z' => Ok(27 + (byte - b'V')),
        _ => Err(RecoveryKeyError::InvalidFormat),
    }
}

/// Encodes a 32-byte master key into a grouped Crockford Base32 recovery key
/// with a 16-bit SHA-256 checksum (`ANCL-XXXXX-…`, 11 groups of 5 chars).
pub fn encode_recovery_key_bytes(key: &[u8; MASTER_KEY_LEN]) -> Zeroizing<String> {
    let digest: Zeroizing<[u8; MASTER_KEY_LEN]> = Zeroizing::new(Sha256::digest(key).into());
    let mut raw = Zeroizing::new([0u8; RAW_PAYLOAD_LEN]);
    raw[..MASTER_KEY_LEN].copy_from_slice(key);
    raw[MASTER_KEY_LEN..].copy_from_slice(&digest[..CHECKSUM_LEN]);

    let mut symbols = Zeroizing::new([0u8; ENCODED_PAYLOAD_LEN]);
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    let mut idx = 0usize;
    for &byte in raw.iter() {
        acc = (acc << 8) | u32::from(byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            symbols[idx] = CROCKFORD_ALPHABET[((acc >> bits) & FIVE_BIT_MASK) as usize];
            idx += 1;
        }
    }
    if bits > 0 {
        symbols[idx] = CROCKFORD_ALPHABET[((acc << (5 - bits)) & FIVE_BIT_MASK) as usize];
    }

    let mut out = Zeroizing::new(String::with_capacity(FORMATTED_LEN));
    out.push_str(RECOVERY_PREFIX);
    for group in symbols.chunks_exact(GROUP_LEN) {
        out.push('-');
        for &ch in group {
            out.push(char::from(ch));
        }
    }
    out
}

/// Decodes and verifies a grouped Crockford Base32 recovery key, tolerating
/// case differences, whitespace, and hyphens, and rejecting any checksum mismatch.
pub fn decode_recovery_key(raw_input: &str) -> Result<Zeroizing<[u8; MASTER_KEY_LEN]>, RecoveryKeyError> {
    let mut cleaned = Zeroizing::new(String::with_capacity(raw_input.len()));
    for ch in raw_input.chars() {
        if ch.is_ascii_whitespace() || ch == '-' {
            continue;
        }
        if !ch.is_ascii_alphanumeric() {
            return Err(RecoveryKeyError::InvalidFormat);
        }
        cleaned.push(ch.to_ascii_uppercase());
    }

    let payload = cleaned
        .strip_prefix(RECOVERY_PREFIX)
        .ok_or(RecoveryKeyError::InvalidFormat)?;
    if payload.len() != ENCODED_PAYLOAD_LEN {
        return Err(RecoveryKeyError::InvalidFormat);
    }

    let mut decoded = Zeroizing::new([0u8; RAW_PAYLOAD_LEN]);
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    let mut out_idx = 0usize;
    for &byte in payload.as_bytes() {
        let val = decode_crockford_symbol(byte)?;
        acc = (acc << 5) | u32::from(val);
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            decoded[out_idx] = ((acc >> bits) & 0xff) as u8;
            out_idx += 1;
        }
    }
    if out_idx != RAW_PAYLOAD_LEN || bits != TRAILING_ZERO_BITS || (acc & TRAILING_PAD_MASK) != 0 {
        return Err(RecoveryKeyError::InvalidFormat);
    }

    let mut key = Zeroizing::new([0u8; MASTER_KEY_LEN]);
    key.copy_from_slice(&decoded[..MASTER_KEY_LEN]);
    let checksum = &decoded[MASTER_KEY_LEN..];
    let expected: Zeroizing<[u8; MASTER_KEY_LEN]> = Zeroizing::new(Sha256::digest(*key).into());
    let diff = (checksum[0] ^ expected[0]) | (checksum[1] ^ expected[1]);
    if diff != 0 {
        return Err(RecoveryKeyError::InvalidChecksum);
    }
    Ok(key)
}

impl LocalVault {
    /// Exports this data directory's `vault.enc` master key as a verifiable
    /// Crockford Base32 recovery key.
    pub fn export_recovery_key(&self) -> PortResult<Zeroizing<String>> {
        let key: MasterKey = self.master_key()?;
        Ok(encode_recovery_key_bytes(&key))
    }

    /// Decodes `key_str` and verifies it decrypts the existing `vault.enc`
    /// (if present) without mutating the active master-key store or caches.
    pub fn verify_recovery_key(&self, key_str: &str) -> PortResult<Zeroizing<[u8; MASTER_KEY_LEN]>> {
        let key: MasterKey = decode_recovery_key(key_str).map_err(|e| Box::new(e) as AdapterError)?;
        let _excl = json::hold(&self.lock_path, false)?;
        self.settle_pending_locked()?;
        self.verify_against_vault_locked(&key)?;
        Ok(key)
    }

    fn verify_against_vault_locked(&self, key: &MasterKey) -> PortResult<()> {
        match fs::read(&self.vault_path) {
            Ok(bytes) => match decrypt_blob(key, self.scope(), &bytes) {
                Ok(_) => Ok(()),
                Err(VaultError::Decrypt) => Err(Box::new(RecoveryKeyError::VaultMismatch)),
                Err(e) => Err(Box::new(e)),
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    /// Restores a `vault.enc` master key from `key_str`, invoking `persist_external`
    /// after verifying against `vault.enc` and before committing to the local key
    /// store — all while holding `vault.lock` exclusively (zero TOCTOU gap).
    pub fn restore_from_recovery_key_with<F>(
        &self,
        key_str: &str,
        persist_external: F,
    ) -> PortResult<Zeroizing<[u8; MASTER_KEY_LEN]>>
    where
        F: FnOnce(&[u8; MASTER_KEY_LEN]) -> Result<(), String>,
    {
        let key: MasterKey = decode_recovery_key(key_str).map_err(|e| Box::new(e) as AdapterError)?;
        let _excl = json::hold(&self.lock_path, false)?;
        self.settle_pending_locked()?;
        self.verify_against_vault_locked(&key)?;
        persist_external(&key).map_err(AdapterError::from)?;
        let account = master_account(self.scope());
        self.keys.store(&account, &key)?;
        self.clear_cache();
        Ok(key)
    }

    /// Restores a `vault.enc` master key from `key_str` into Keychain.
    ///
    /// Verifies that `key_str` decrypts the existing `vault.enc` (if present)
    /// BEFORE writing to Keychain so a wrong key never clobbers Keychain.
    pub fn restore_from_recovery_key(&self, key_str: &str) -> PortResult<()> {
        self.restore_from_recovery_key_with(key_str, |_| Ok(()))?;
        Ok(())
    }
}

impl Vault {
    /// Exports the active `LocalVault` master key as a verifiable recovery key.
    pub fn export_recovery_key(&self) -> PortResult<Zeroizing<String>> {
        let store = self.current()?;
        match &*store {
            Store::Keychain(local) => local.export_recovery_key(),
            _ => Err(Box::new(RecoveryKeyError::UnsupportedStore)),
        }
    }

    /// Verifies `key_str` against `vault.enc` without mutating the active key
    /// backend or caches, returning the decoded 32-byte key on success.
    pub fn verify_recovery_key(&self, key_str: &str) -> PortResult<Zeroizing<[u8; MASTER_KEY_LEN]>> {
        let _held = self.hold_writes()?;
        let store = self.current()?;
        match &*store {
            Store::Keychain(local) => local.verify_recovery_key(key_str),
            _ => Err(Box::new(RecoveryKeyError::UnsupportedStore)),
        }
    }

    /// Atomically verifies `key_str` against `vault.enc`, invokes `persist_external`
    /// (e.g. Windows DPAPI persistence), and commits the key to the active store
    /// while holding both `hold_writes()` and `vault.lock`.
    pub fn restore_from_recovery_key_with<F>(
        &self,
        key_str: &str,
        persist_external: F,
    ) -> PortResult<Zeroizing<[u8; MASTER_KEY_LEN]>>
    where
        F: FnOnce(&[u8; MASTER_KEY_LEN]) -> Result<(), String>,
    {
        let _held = self.hold_writes()?;
        let store = self.current()?;
        match &*store {
            Store::Keychain(local) => {
                let key = local.restore_from_recovery_key_with(key_str, persist_external)?;
                self.clear_memory_caches();
                Ok(key)
            }
            _ => Err(Box::new(RecoveryKeyError::UnsupportedStore)),
        }
    }

    /// Verifies and restores a `LocalVault` master key into macOS Keychain,
    /// invalidating all cached keys on success.
    pub fn restore_from_recovery_key(&self, key_str: &str) -> PortResult<()> {
        self.restore_from_recovery_key_with(key_str, |_| Ok(()))?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "vault_recovery_tests.rs"]
mod tests;
