//! On-demand, read-only inspection of Camoufox saved logins (`logins.db` /
//! `logins.json` + `key4.db`) for a profile with the Browser module installed.
//!
//! Reads the browser's files via the existing `FileAsk::Home` + `FileAsk::Peek`
//! protocol (works on every VM image without restarting or closing the browser)
//! and decodes Mozilla NSS records completely in memory.

use std::collections::BTreeSet;

use anclav_domain::{
    BROWSER_DATA_DIR, BROWSER_LOGINS_MAX, BrowserLoginRevealed, BrowserLoginSummary, BrowserLoginsOutcome,
    CHUNK_BYTES, FileAnswer, FileAsk, FileRefusal, GuestPath, ProfileId, ProfileVaultError, VaultEntryInput,
    apply_sqlite_wal, decode_browser_logins, decode_browser_logins_db,
};
use zeroize::Zeroizing;

use crate::error::{AppError, StepExt};
use crate::ports::{MachineRuntime, ProfileStore, RuntimeStatus, SecretVault};
use crate::profile_vault::{ProfileVaultService, VaultBulkImportOutcome, vault_label_from_hostname};
use crate::stored::load;

/// Maximum `logins.db` bytes read from the guest (8 MiB).
const MAX_LOGINS_DB_BYTES: u64 = 8 * 1024 * 1024;
/// Maximum `logins.json` bytes read from the guest (2 MiB).
const MAX_LOGINS_JSON_BYTES: u64 = 2 * 1024 * 1024;
/// Maximum `key4.db` bytes read from the guest (4 MiB).
const MAX_KEY4_DB_BYTES: u64 = 4 * 1024 * 1024;

/// Status and redacted metadata of saved logins inside a profile's browser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrowserLoginsList {
    Ready(Vec<BrowserLoginSummary>),
    NoBrowser,
    MachineStopped,
    PrimaryPasswordProtected,
}

/// Converts a decoded browser login into a normalized [`VaultEntryInput`].
pub fn browser_login_to_vault_input(login: BrowserLoginRevealed) -> VaultEntryInput {
    let label = vault_label_from_hostname(&login.hostname);
    VaultEntryInput {
        label,
        username: login.username,
        url: (!login.hostname.trim().is_empty()).then_some(login.hostname),
        secret: login.password,
        totp_secret: None,
        notes: None,
    }
}

/// Read-only access to saved Camoufox browser logins for one profile.
#[derive(Debug)]
pub struct BrowserLoginsService<'a, S, R> {
    pub store: &'a S,
    pub runtime: &'a R,
}

impl<S: ProfileStore, R: MachineRuntime> BrowserLoginsService<'_, S, R> {
    /// Lists redacted metadata for saved logins in `id`'s browser.
    pub fn list(&self, id: &ProfileId) -> Result<BrowserLoginsList, AppError> {
        let profile = load(self.store, id)?;
        if !profile.has_browser() {
            return Ok(BrowserLoginsList::NoBrowser);
        }
        if !matches!(
            self.runtime.status(id).step("machine status")?,
            RuntimeStatus::Running { .. }
        ) {
            return Ok(BrowserLoginsList::MachineStopped);
        }
        match self.load_decoded(id)? {
            None => Ok(BrowserLoginsList::Ready(Vec::new())),
            Some(BrowserLoginsOutcome::PrimaryPasswordProtected) => {
                Ok(BrowserLoginsList::PrimaryPasswordProtected)
            }
            Some(BrowserLoginsOutcome::Ready(logins)) => {
                let mut summaries: Vec<BrowserLoginSummary> =
                    logins.iter().map(BrowserLoginRevealed::summary).collect();
                summaries.sort_by(|a, b| {
                    a.hostname
                        .to_lowercase()
                        .cmp(&b.hostname.to_lowercase())
                        .then_with(|| a.username.to_lowercase().cmp(&b.username.to_lowercase()))
                        .then_with(|| a.id.cmp(&b.id))
                });
                Ok(BrowserLoginsList::Ready(summaries))
            }
        }
    }

    /// Reveals one saved browser login (with password) by its `login_id`.
    pub fn reveal(&self, id: &ProfileId, login_id: &str) -> Result<BrowserLoginRevealed, AppError> {
        let profile = load(self.store, id)?;
        if !profile.has_browser() {
            return Err(AppError::BrowserNotInstalled(id.clone()));
        }
        if !matches!(
            self.runtime.status(id).step("machine status")?,
            RuntimeStatus::Running { .. }
        ) {
            return Err(AppError::NotRunning(id.clone()));
        }
        match self.load_decoded(id)? {
            Some(BrowserLoginsOutcome::Ready(logins)) => logins
                .into_iter()
                .find(|entry| entry.id == login_id)
                .ok_or_else(|| ProfileVaultError::EntryNotFound.into()),
            _ => Err(ProfileVaultError::EntryNotFound.into()),
        }
    }

    /// Imports all saved browser logins into `id`'s vault in one guest read and
    /// one locked vault update, skipping duplicates and stopping at the vault cap.
    pub fn import_all_to_vault<V: SecretVault>(
        &self,
        vault_svc: &ProfileVaultService<'_, S, V>,
        id: &ProfileId,
        now_unix: u64,
    ) -> Result<VaultBulkImportOutcome, AppError> {
        let profile = load(self.store, id)?;
        if !profile.has_browser() {
            return Err(AppError::BrowserNotInstalled(id.clone()));
        }
        if !matches!(
            self.runtime.status(id).step("machine status")?,
            RuntimeStatus::Running { .. }
        ) {
            return Err(AppError::NotRunning(id.clone()));
        }
        match self.load_decoded(id)? {
            None => Ok(VaultBulkImportOutcome {
                imported: 0,
                duplicates: 0,
                limit_reached: 0,
                primary_password_protected: false,
                entries: vault_svc.list(id)?,
            }),
            Some(BrowserLoginsOutcome::PrimaryPasswordProtected) => Ok(VaultBulkImportOutcome {
                imported: 0,
                duplicates: 0,
                limit_reached: 0,
                primary_password_protected: true,
                entries: vault_svc.list(id)?,
            }),
            Some(BrowserLoginsOutcome::Ready(mut logins)) => {
                logins.sort_by(|a, b| {
                    a.hostname
                        .to_lowercase()
                        .cmp(&b.hostname.to_lowercase())
                        .then_with(|| a.username.to_lowercase().cmp(&b.username.to_lowercase()))
                        .then_with(|| a.id.cmp(&b.id))
                });
                let inputs = logins.into_iter().map(browser_login_to_vault_input).collect();
                vault_svc.add_many_dedup(id, inputs, now_unix)
            }
        }
    }

    fn load_decoded(&self, id: &ProfileId) -> Result<Option<BrowserLoginsOutcome>, AppError> {
        let FileAnswer::Home { path: home } =
            self.runtime.files(id, FileAsk::Home).step("read guest home")??
        else {
            return Ok(None);
        };
        let base = format!("{}/{BROWSER_DATA_DIR}", home.as_str());
        let Some(key4_bytes) = self.read_sqlite_file(id, &format!("{base}/key4.db"), MAX_KEY4_DB_BYTES)?
        else {
            return Ok(None);
        };

        let logins_db_bytes = self.read_sqlite_file(id, &format!("{base}/logins.db"), MAX_LOGINS_DB_BYTES)?;

        let json_path =
            GuestPath::try_from(format!("{base}/logins.json")).map_err(|_| FileRefusal::Failed)?;
        let logins_json_bytes = self.read_optional_file(id, &json_path, MAX_LOGINS_JSON_BYTES)?;

        if logins_db_bytes.is_none() && logins_json_bytes.is_none() {
            return Ok(None);
        }

        let mut merged = Vec::new();
        if let Some(db_bytes) = logins_db_bytes {
            match decode_browser_logins_db(&db_bytes, &key4_bytes) {
                BrowserLoginsOutcome::PrimaryPasswordProtected => {
                    return Ok(Some(BrowserLoginsOutcome::PrimaryPasswordProtected));
                }
                BrowserLoginsOutcome::Ready(entries) => merged = entries,
            }
        }
        if let Some(json_bytes) = logins_json_bytes {
            match decode_browser_logins(&json_bytes, &key4_bytes) {
                BrowserLoginsOutcome::PrimaryPasswordProtected => {
                    return Ok(Some(BrowserLoginsOutcome::PrimaryPasswordProtected));
                }
                BrowserLoginsOutcome::Ready(entries) => merge_unique_logins(&mut merged, entries),
            }
        }
        Ok(Some(BrowserLoginsOutcome::Ready(merged)))
    }

    /// Reads a `SQLite` database file together with its optional `-wal` sidecar
    /// and replays committed WAL frames in memory so logins saved during an
    /// active browser session are visible immediately without waiting for a
    /// checkpoint. If `-wal` exists but is empty (just truncated by a checkpoint
    /// mid-read), re-reads the main database once to catch checkpointed pages.
    fn read_sqlite_file(
        &self,
        id: &ProfileId,
        base_path: &str,
        max_bytes: u64,
    ) -> Result<Option<Zeroizing<Vec<u8>>>, AppError> {
        let db_path = GuestPath::try_from(base_path.to_owned()).map_err(|_| FileRefusal::Failed)?;
        let Some(db_bytes) = self.read_optional_file(id, &db_path, max_bytes)? else {
            return Ok(None);
        };
        let wal_path = GuestPath::try_from(format!("{base_path}-wal")).map_err(|_| FileRefusal::Failed)?;
        match self.read_optional_file(id, &wal_path, max_bytes)? {
            Some(wal) if !wal.is_empty() => {
                if let Some(merged) = apply_sqlite_wal(&db_bytes, &wal) {
                    return Ok(Some(Zeroizing::new(merged)));
                }
            }
            Some(_) => {
                if let Some(fresh_db) = self.read_optional_file(id, &db_path, max_bytes)? {
                    return Ok(Some(fresh_db));
                }
            }
            None => {}
        }
        Ok(Some(db_bytes))
    }

    fn read_optional_file(
        &self,
        id: &ProfileId,
        path: &GuestPath,
        max_bytes: u64,
    ) -> Result<Option<Zeroizing<Vec<u8>>>, AppError> {
        let mut out = Zeroizing::new(Vec::new());
        let mut offset = 0u64;
        loop {
            let reply = self
                .runtime
                .files(
                    id,
                    FileAsk::Peek {
                        path: path.clone(),
                        offset,
                    },
                )
                .step("read browser login file")?;
            let (chunk, total_size) = match reply {
                Ok(FileAnswer::Peeked { bytes, size }) if bytes.0.len() <= CHUNK_BYTES => (bytes.0, size),
                Err(FileRefusal::NotFound | FileRefusal::NotAFile) => return Ok(None),
                Err(other) => return Err(other.into()),
                Ok(_) => return Err(FileRefusal::Failed.into()),
            };
            if total_size > max_bytes || offset.saturating_add(chunk.len() as u64) > max_bytes {
                return Err(FileRefusal::TooLarge.into());
            }
            if chunk.is_empty() {
                break;
            }
            offset += chunk.len() as u64;
            out.extend_from_slice(&chunk);
            if offset >= total_size {
                break;
            }
        }
        Ok(Some(out))
    }
}

/// Appends `extra` logins into `merged`, skipping entries whose `id` or
/// `(hostname, username)` pair already exists and capping at [`BROWSER_LOGINS_MAX`].
fn merge_unique_logins(merged: &mut Vec<BrowserLoginRevealed>, extra: Vec<BrowserLoginRevealed>) {
    if merged.len() >= BROWSER_LOGINS_MAX {
        return;
    }
    let mut seen_ids: BTreeSet<String> = merged.iter().map(|e| e.id.clone()).collect();
    let mut seen_pairs: BTreeSet<(String, String)> = merged
        .iter()
        .map(|e| (e.hostname.clone(), e.username.clone()))
        .collect();
    for entry in extra {
        if merged.len() >= BROWSER_LOGINS_MAX {
            break;
        }
        let pair = (entry.hostname.clone(), entry.username.clone());
        if seen_ids.contains(&entry.id) || seen_pairs.contains(&pair) {
            continue;
        }
        seen_ids.insert(entry.id.clone());
        seen_pairs.insert(pair);
        merged.push(entry);
    }
}

#[cfg(test)]
#[path = "browser_logins_tests.rs"]
mod tests;
