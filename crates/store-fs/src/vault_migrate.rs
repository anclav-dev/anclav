//! Safe one-time lazy migration from legacy per-profile / per-server Keychain
//! items (`anclav.exit`, `anclav.server`, and read-only legacy `enclave.exit`,
//! `enclave.server`) into `<ANCLAV_HOME>/vault.enc`
//! encrypted with a single master key (`anclav.vault` / `<scope>.master`).
//!
//! Legacy `enclave.*` items are strictly read-only and never
//! deleted so existing data can never be broken.
//! `anclav.exit` / `anclav.server` items are deleted (best-effort) ONLY after
//! `vault.enc` has been written atomically, re-read from disk, decrypted, and
//! verified equal to the migrated secrets, and ONLY when this data directory
//! owns its scope (`delete_legacy == true`).

use std::fmt;
use std::fs;
use std::path::Path;

use anclav_app::AdapterError;
use anclav_domain::{ProfileSecrets, ServerId, ServerSecrets, VaultId};

use crate::local_vault::MasterKeyProvider;
use crate::servers::SERVER_SERVICE;
use crate::vault::KEYCHAIN_SERVICE;
use crate::vault_crypto::{
    MasterKey, VaultBlob, VaultError, decrypt_blob, encrypt_blob, generate_master_key, master_account,
    write_vault_atomic,
};

type PortResult<T> = Result<T, AdapterError>;

/// Legacy Keychain services checked for profile secrets (`anclav.*` > `enclave.*`).
pub(crate) const LEGACY_EXIT_SERVICES: [&str; 2] = ["enclave.exit", KEYCHAIN_SERVICE];
/// Legacy Keychain services checked for server secrets (`anclav.*` > `enclave.*`).
pub(crate) const LEGACY_SERVER_SERVICES: [&str; 2] = ["enclave.server", SERVER_SERVICE];
/// Only Anclav's own legacy services may ever be cleaned up after migration.
const DELETABLE_LEGACY_SERVICES: [&str; 2] = [KEYCHAIN_SERVICE, SERVER_SERVICE];

/// Legacy per-item Keychain reader/deleter (mockable in unit tests).
pub(crate) trait LegacySource: fmt::Debug + Send + Sync {
    /// Lists account names under `service` without reading secret payloads.
    fn accounts(&self, service: &'static str) -> PortResult<Vec<String>>;
    fn read_profile(&self, service: &'static str, account: &str) -> PortResult<ProfileSecrets>;
    fn read_server(&self, service: &'static str, account: &str) -> PortResult<ServerSecrets>;
    fn delete(&self, service: &'static str, account: &str) -> PortResult<()>;
}

/// Real macOS Keychain implementation of [`LegacySource`].
#[cfg(target_os = "macos")]
#[derive(Debug, Default)]
pub(crate) struct KeychainLegacySource;

#[cfg(target_os = "macos")]
impl LegacySource for KeychainLegacySource {
    fn accounts(&self, service: &'static str) -> PortResult<Vec<String>> {
        crate::vault::keychain::accounts(service)
    }

    fn read_profile(&self, service: &'static str, account: &str) -> PortResult<ProfileSecrets> {
        crate::vault::keychain::read_item(service, account)
    }

    fn read_server(&self, service: &'static str, account: &str) -> PortResult<ServerSecrets> {
        crate::vault::keychain::read_item(service, account)
    }

    fn delete(&self, service: &'static str, account: &str) -> PortResult<()> {
        crate::vault::keychain::forget_item(service, account)
    }
}

/// Reference to a deletable Anclav legacy Keychain item (`anclav.exit` / `anclav.server`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LegacyRef {
    pub service: &'static str,
    pub account: String,
}

/// Reads all legacy Keychain items for `scope` into a [`VaultBlob`] without
/// mutating anything. Returns the blob and the list of Anclav-owned legacy
/// items eligible for cleanup (`enclave.*` items are never included).
pub(crate) fn read_legacy(scope: &str, legacy: &dyn LegacySource) -> PortResult<(VaultBlob, Vec<LegacyRef>)> {
    let prefix = format!("{scope}.");
    let mut blob = VaultBlob::default();
    let mut deletable = Vec::new();

    for service in LEGACY_EXIT_SERVICES {
        for account in legacy.accounts(service)? {
            let Some(id_str) = account.strip_prefix(&prefix) else {
                continue;
            };
            let Ok(vault_id) = VaultId::try_from(id_str.to_owned()) else {
                continue;
            };
            let secrets = legacy.read_profile(service, &account)?;
            if !secrets.is_empty() {
                blob.profiles.insert(vault_id, secrets);
            }
            if DELETABLE_LEGACY_SERVICES.contains(&service) {
                deletable.push(LegacyRef { service, account });
            }
        }
    }

    for service in LEGACY_SERVER_SERVICES {
        for account in legacy.accounts(service)? {
            let Some(id_str) = account.strip_prefix(&prefix) else {
                continue;
            };
            let Ok(server_id) = ServerId::try_from(id_str.to_owned()) else {
                continue;
            };
            let secrets = legacy.read_server(service, &account)?;
            if !secrets.is_empty() {
                blob.servers.insert(server_id, secrets);
            }
            if DELETABLE_LEGACY_SERVICES.contains(&service) {
                deletable.push(LegacyRef { service, account });
            }
        }
    }

    Ok((blob, deletable))
}

/// Initializes `vault.enc` under the caller's exclusive `vault.lock`:
///
/// 1. Reads any legacy Keychain items for `scope` (aborts on any error).
/// 2. Loads the single 32-byte master key from `keys` (read-only elsewhere
///    too), creating one only when none exists anywhere.
/// 3. Encrypts and writes `vault.enc` atomically.
/// 4. Re-reads and decrypts `vault.enc` from disk to verify equality; removes
///    the unverified file if verification fails.
/// 5. Only after verification succeeds and when `delete_legacy` is `true`,
///    best-effort deletes migrated `anclav.exit` / `anclav.server` items
///    (never `enclave.*`).
pub(crate) fn migrate_or_init(
    vault_path: &Path,
    scope: &str,
    keys: &dyn MasterKeyProvider,
    legacy: &dyn LegacySource,
    delete_legacy: bool,
) -> PortResult<(MasterKey, VaultBlob)> {
    let (blob, deletable) = read_legacy(scope, legacy)?;

    let account = master_account(scope);
    // A key that exists anywhere (it may encrypt a copy's or a backup's
    // `vault.enc`, or staged transfers) is reused; one that cannot be read is
    // an error, never a reason to make another.
    let key = if let Some(existing) = keys.load(&account)? {
        existing
    } else if let Some(elsewhere) = keys.load_legacy(&account)? {
        keys.store(&account, &elsewhere)?;
        elsewhere
    } else {
        let fresh = generate_master_key();
        keys.store(&account, &fresh)?;
        fresh
    };

    let encoded = encrypt_blob(&key, scope, &blob)?;
    write_vault_atomic(vault_path, &encoded)?;

    // Read-back verification from disk before removing any legacy Keychain item.
    let verified = fs::read(vault_path)
        .map_err(|e| Box::new(VaultError::Io(e)) as AdapterError)
        .and_then(|on_disk| decrypt_blob(&key, scope, &on_disk).map_err(|e| Box::new(e) as AdapterError));
    match verified {
        Ok(read_back) if read_back == blob => {}
        Ok(_) => {
            let _ = fs::remove_file(vault_path);
            return Err(Box::new(VaultError::Decrypt));
        }
        Err(e) => {
            let _ = fs::remove_file(vault_path);
            return Err(e);
        }
    }

    if delete_legacy {
        for item in deletable {
            let _ = legacy.delete(item.service, &item.account);
        }
    }

    Ok((key, blob))
}

#[cfg(test)]
#[path = "vault_migrate_tests.rs"]
mod tests;
