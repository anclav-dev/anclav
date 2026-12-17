//! Strictly per-profile encrypted credentials & data vault use cases.
//!
//! Entries are kept inside `ProfileSecrets::vault` via [`SecretVault`]
//! (`vault.enc`, Keychain, 1Password, or Bitwarden) and never reach the guest VM.

use std::collections::BTreeSet;

use anclav_domain::{
    ProfileId, ProfileVaultError, TotpCode, VAULT_ENTRIES_MAX, VAULT_LABEL_MAX, VaultEntry, VaultEntryId,
    VaultEntryInput, VaultEntrySummary, generate_totp, parse_totp,
};

use crate::error::{AppError, StepExt};
use crate::ports::{ProfileStore, SecretVault};
use crate::stored::{Locked, load, vault_key};

/// Outcome of bulk-importing entries into a profile's vault (redacted summaries only).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultBulkImportOutcome {
    pub imported: usize,
    pub duplicates: usize,
    pub limit_reached: usize,
    pub primary_password_protected: bool,
    pub entries: Vec<VaultEntrySummary>,
}

/// Derives a normalized Vault label from a browser login origin/URL (strips
/// scheme, path, and leading `www.`, bounded to [`VAULT_LABEL_MAX`]).
pub fn vault_label_from_hostname(hostname: &str) -> String {
    let trimmed = hostname.trim();
    let without_scheme = if trimmed
        .get(.."https://".len())
        .is_some_and(|p| p.eq_ignore_ascii_case("https://"))
    {
        &trimmed["https://".len()..]
    } else if trimmed
        .get(.."http://".len())
        .is_some_and(|p| p.eq_ignore_ascii_case("http://"))
    {
        &trimmed["http://".len()..]
    } else {
        trimmed
    };
    let host_part = without_scheme.split('/').next().unwrap_or(without_scheme);
    let host = if host_part
        .get(.."www.".len())
        .is_some_and(|p| p.eq_ignore_ascii_case("www."))
    {
        &host_part["www.".len()..]
    } else {
        host_part
    };
    if host.is_empty() {
        "Browser login".to_owned()
    } else {
        host.chars().take(VAULT_LABEL_MAX).collect()
    }
}

fn sorted_summaries(entries: &[VaultEntry]) -> Vec<VaultEntrySummary> {
    let mut items: Vec<VaultEntrySummary> = entries.iter().map(VaultEntry::summary).collect();
    items.sort_by(|a, b| {
        a.label
            .to_lowercase()
            .cmp(&b.label.to_lowercase())
            .then_with(|| a.username.to_lowercase().cmp(&b.username.to_lowercase()))
            .then_with(|| a.id.cmp(&b.id))
    });
    items
}

type DedupKey = (String, String);

fn dedup_keys(label: &str, url: Option<&str>, username: &str) -> [Option<DedupKey>; 2] {
    let user = username.trim().to_lowercase();
    let label_norm = label.trim().to_lowercase();
    let primary = (!label_norm.is_empty()).then(|| (label_norm, user.clone()));
    let by_url = url
        .map(str::trim)
        .filter(|u| !u.is_empty())
        .map(|u| (vault_label_from_hostname(u).to_lowercase(), user));
    [primary, by_url]
}

/// Use cases for a profile's encrypted credentials & TOTP vault.
#[derive(Debug)]
pub struct ProfileVaultService<'a, S, V> {
    pub store: &'a S,
    pub vault: &'a V,
}

impl<S: ProfileStore, V: SecretVault> ProfileVaultService<'_, S, V> {
    /// Lists redacted metadata for all entries in `id`'s vault (no secrets returned).
    pub fn list(&self, id: &ProfileId) -> Result<Vec<VaultEntrySummary>, AppError> {
        let profile = load(self.store, id)?;
        let Some(key) = &profile.vault_id else {
            return Ok(Vec::new());
        };
        let secrets = self.vault.get(key).step("read the profile's vault")?;
        Ok(sorted_summaries(&secrets.vault))
    }

    /// Reveals a single entry (password, TOTP secret, notes) on explicit user request.
    pub fn reveal(&self, id: &ProfileId, entry_id: &VaultEntryId) -> Result<VaultEntry, AppError> {
        let profile = load(self.store, id)?;
        let Some(key) = &profile.vault_id else {
            return Err(ProfileVaultError::EntryNotFound.into());
        };
        let secrets = self.vault.get(key).step("read the profile's vault")?;
        secrets
            .vault
            .into_iter()
            .find(|e| &e.id == entry_id)
            .ok_or_else(|| ProfileVaultError::EntryNotFound.into())
    }

    /// Computes the live RFC 6238 TOTP code for one entry at `now_unix`.
    pub fn totp_code(
        &self,
        id: &ProfileId,
        entry_id: &VaultEntryId,
        now_unix: u64,
    ) -> Result<TotpCode, AppError> {
        let entry = self.reveal(id, entry_id)?;
        let Some(raw) = entry.totp_secret else {
            return Err(ProfileVaultError::NoTotp.into());
        };
        let cfg = parse_totp(raw.as_str())?;
        Ok(generate_totp(&cfg, now_unix)?)
    }

    /// Adds a new entry to `id`'s vault under the profile lock.
    pub fn add(
        &self,
        id: &ProfileId,
        input: VaultEntryInput,
        now_unix: u64,
    ) -> Result<VaultEntrySummary, AppError> {
        let locked = Locked::take(self.store, id)?;
        let (_, summary) = locked.update(|profile| {
            let key = vault_key(profile);
            let mut secrets = self.vault.get(&key).step("read the profile's vault")?;
            if secrets.vault.len() >= VAULT_ENTRIES_MAX {
                return Err(ProfileVaultError::TooManyEntries {
                    max: VAULT_ENTRIES_MAX,
                }
                .into());
            }
            let entry_id = loop {
                let candidate = VaultEntryId::generate(&mut rand::rng());
                if !secrets.vault.iter().any(|e| e.id == candidate) {
                    break candidate;
                }
            };
            let entry = VaultEntry::from_input(entry_id, input, now_unix)?;
            let summary = entry.summary();
            secrets.vault.push(entry);
            self.vault
                .set(&key, &secrets)
                .step("keep the profile's vault entry")?;
            Ok(summary)
        })?;
        Ok(summary)
    }

    /// Imports a batch of entries under a single profile lock, deduplicating
    /// case-insensitively by `(label, username)` or `(normalized url host, username)`
    /// and stopping cleanly at [`VAULT_ENTRIES_MAX`].
    pub fn add_many_dedup(
        &self,
        id: &ProfileId,
        inputs: Vec<VaultEntryInput>,
        now_unix: u64,
    ) -> Result<VaultBulkImportOutcome, AppError> {
        let locked = Locked::take(self.store, id)?;
        let (_, outcome) = locked.update(|profile| {
            let key = vault_key(profile);
            let mut secrets = self.vault.get(&key).step("read the profile's vault")?;
            let mut seen: BTreeSet<DedupKey> = BTreeSet::new();
            for existing in &secrets.vault {
                for key in dedup_keys(&existing.label, existing.url.as_deref(), &existing.username)
                    .into_iter()
                    .flatten()
                {
                    seen.insert(key);
                }
            }

            let mut imported = 0usize;
            let mut duplicates = 0usize;
            let mut limit_reached = 0usize;
            let mut rng = rand::rng();
            for input in inputs {
                let keys = dedup_keys(&input.label, input.url.as_deref(), &input.username);
                if keys.iter().flatten().any(|k| seen.contains(k)) {
                    duplicates += 1;
                    continue;
                }
                if secrets.vault.len() >= VAULT_ENTRIES_MAX {
                    limit_reached += 1;
                    continue;
                }
                let entry_id = loop {
                    let candidate = VaultEntryId::generate(&mut rng);
                    if !secrets.vault.iter().any(|e| e.id == candidate) {
                        break candidate;
                    }
                };
                if let Ok(entry) = VaultEntry::from_input(entry_id, input, now_unix) {
                    for key in dedup_keys(&entry.label, entry.url.as_deref(), &entry.username)
                        .into_iter()
                        .flatten()
                    {
                        seen.insert(key);
                    }
                    secrets.vault.push(entry);
                    imported += 1;
                }
            }

            if imported > 0 {
                self.vault
                    .set(&key, &secrets)
                    .step("keep the profile's vault entries")?;
            }
            let entries = sorted_summaries(&secrets.vault);
            Ok(VaultBulkImportOutcome {
                imported,
                duplicates,
                limit_reached,
                primary_password_protected: false,
                entries,
            })
        })?;
        Ok(outcome)
    }

    /// Updates an existing entry in `id`'s vault under the profile lock.
    pub fn update(
        &self,
        id: &ProfileId,
        entry_id: &VaultEntryId,
        input: VaultEntryInput,
        now_unix: u64,
    ) -> Result<VaultEntrySummary, AppError> {
        let locked = Locked::take(self.store, id)?;
        let (_, summary) = locked.update(|profile| {
            let Some(key) = profile.vault_id.clone() else {
                return Err(ProfileVaultError::EntryNotFound.into());
            };
            let mut secrets = self.vault.get(&key).step("read the profile's vault")?;
            let Some(slot) = secrets.vault.iter_mut().find(|e| &e.id == entry_id) else {
                return Err(ProfileVaultError::EntryNotFound.into());
            };
            let next = VaultEntry::from_input(entry_id.clone(), input, now_unix)?;
            let summary = next.summary();
            *slot = next;
            self.vault
                .set(&key, &secrets)
                .step("update the profile's vault entry")?;
            Ok(summary)
        })?;
        Ok(summary)
    }

    /// Deletes one entry from `id`'s vault under the profile lock.
    pub fn remove(&self, id: &ProfileId, entry_id: &VaultEntryId) -> Result<(), AppError> {
        let locked = Locked::take(self.store, id)?;
        let _ = locked.update(|profile| {
            let Some(key) = profile.vault_id.clone() else {
                return Err(ProfileVaultError::EntryNotFound.into());
            };
            let mut secrets = self.vault.get(&key).step("read the profile's vault")?;
            let before = secrets.vault.len();
            secrets.vault.retain(|e| &e.id != entry_id);
            if secrets.vault.len() == before {
                return Err(ProfileVaultError::EntryNotFound.into());
            }
            self.vault
                .set(&key, &secrets)
                .step("remove the profile's vault entry")?;
            Ok(())
        })?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "profile_vault_tests.rs"]
mod tests;
