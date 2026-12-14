//! Host-side in-memory store for previewed cookie imports and prepared live
//! cookie exports. Every token is scoped to its owning [`ProfileId`], bounded
//! to a 10-minute TTL, FIFO-capped, and redacted in [`fmt::Debug`].

use std::collections::VecDeque;
use std::fmt;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use anclav_app::{CookieImportPreview, PreparedCookieExport};
use anclav_domain::{CookieExportFormat, ProfileId};
use rand::Rng;
use zeroize::Zeroize;

pub(crate) const MAX_PENDING: usize = 8;
pub(crate) const PENDING_TTL: Duration = Duration::from_secs(10 * 60);

struct PendingEntry<T> {
    token: String,
    profile_id: ProfileId,
    created: Instant,
    data: T,
}

/// Host-side in-memory store of previewed imports and prepared live exports.
/// Raw cookie values are never printed in [`fmt::Debug`].
#[derive(Default)]
pub struct PendingCookies {
    imports: Mutex<VecDeque<PendingEntry<CookieImportPreview>>>,
    exports: Mutex<VecDeque<PendingEntry<PreparedCookieExport>>>,
}

impl fmt::Debug for PendingCookies {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let imports = self.imports.lock().unwrap_or_else(PoisonError::into_inner).len();
        let exports = self.exports.lock().unwrap_or_else(PoisonError::into_inner).len();
        f.debug_struct("PendingCookies")
            .field("imports", &imports)
            .field("exports", &exports)
            .finish()
    }
}

impl PendingCookies {
    fn new_token() -> String {
        format!("{:032x}", rand::rng().random::<u128>())
    }

    fn prune<T>(queue: &mut VecDeque<PendingEntry<T>>, now: Instant) {
        queue.retain(|e| now.saturating_duration_since(e.created) < PENDING_TTL);
    }

    pub(crate) fn insert_import(&self, token: String, profile_id: ProfileId, preview: CookieImportPreview) {
        self.insert_import_at(token, profile_id, preview, Instant::now());
    }

    pub(crate) fn store_import(&self, profile_id: ProfileId, preview: CookieImportPreview) -> String {
        self.store_import_at(profile_id, preview, Instant::now())
    }

    pub(crate) fn take_import(&self, profile_id: &ProfileId, token: &str) -> Option<CookieImportPreview> {
        self.take_import_at(profile_id, token, Instant::now())
    }

    pub(crate) fn store_export(&self, profile_id: ProfileId, prepared: PreparedCookieExport) -> String {
        self.store_export_at(profile_id, prepared, Instant::now())
    }

    pub(crate) fn has_export(&self, profile_id: &ProfileId, token: &str) -> bool {
        self.has_export_at(profile_id, token, Instant::now())
    }

    pub(crate) fn render_export(
        &self,
        profile_id: &ProfileId,
        token: &str,
        format: CookieExportFormat,
        selected_domains: Option<&[String]>,
        excluded_domains: Option<&[String]>,
        include_snapshot: bool,
    ) -> Option<(String, usize)> {
        self.render_export_at(
            profile_id,
            token,
            format,
            selected_domains,
            excluded_domains,
            include_snapshot,
            Instant::now(),
        )
    }

    pub(crate) fn discard(&self, token: &str) {
        let now = Instant::now();
        let mut imports = self.imports.lock().unwrap_or_else(PoisonError::into_inner);
        Self::prune(&mut imports, now);
        imports.retain(|e| e.token != token);
        drop(imports);

        let mut exports = self.exports.lock().unwrap_or_else(PoisonError::into_inner);
        Self::prune(&mut exports, now);
        exports.retain(|e| e.token != token);
    }

    /// Immediately drops all pending cookie import previews and prepared
    /// exports from memory, zeroizing their tokens (used by `panic_lock_all`).
    pub fn clear_all(&self) {
        let mut imports = self.imports.lock().unwrap_or_else(PoisonError::into_inner);
        for entry in &mut *imports {
            entry.token.zeroize();
        }
        imports.clear();
        drop(imports);

        let mut exports = self.exports.lock().unwrap_or_else(PoisonError::into_inner);
        for entry in &mut *exports {
            entry.token.zeroize();
        }
        exports.clear();
    }

    pub(crate) fn insert_import_at(
        &self,
        token: String,
        profile_id: ProfileId,
        preview: CookieImportPreview,
        now: Instant,
    ) {
        let mut queue = self.imports.lock().unwrap_or_else(PoisonError::into_inner);
        Self::prune(&mut queue, now);
        queue.retain(|e| e.token != token);
        while queue.len() >= MAX_PENDING {
            queue.pop_front();
        }
        queue.push_back(PendingEntry {
            token,
            profile_id,
            created: now,
            data: preview,
        });
    }

    pub(crate) fn store_import_at(
        &self,
        profile_id: ProfileId,
        preview: CookieImportPreview,
        now: Instant,
    ) -> String {
        let token = Self::new_token();
        self.insert_import_at(token.clone(), profile_id, preview, now);
        token
    }

    pub(crate) fn take_import_at(
        &self,
        profile_id: &ProfileId,
        token: &str,
        now: Instant,
    ) -> Option<CookieImportPreview> {
        let mut queue = self.imports.lock().unwrap_or_else(PoisonError::into_inner);
        Self::prune(&mut queue, now);
        let pos = queue
            .iter()
            .position(|e| e.token == token && &e.profile_id == profile_id)?;
        queue.remove(pos).map(|e| e.data)
    }

    pub(crate) fn store_export_at(
        &self,
        profile_id: ProfileId,
        prepared: PreparedCookieExport,
        now: Instant,
    ) -> String {
        let token = Self::new_token();
        let mut queue = self.exports.lock().unwrap_or_else(PoisonError::into_inner);
        Self::prune(&mut queue, now);
        while queue.len() >= MAX_PENDING {
            queue.pop_front();
        }
        queue.push_back(PendingEntry {
            token: token.clone(),
            profile_id,
            created: now,
            data: prepared,
        });
        token
    }

    pub(crate) fn has_export_at(&self, profile_id: &ProfileId, token: &str, now: Instant) -> bool {
        let mut queue = self.exports.lock().unwrap_or_else(PoisonError::into_inner);
        Self::prune(&mut queue, now);
        queue
            .iter()
            .any(|e| e.token == token && &e.profile_id == profile_id)
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "clock-injectable export rendering for unit tests"
    )]
    pub(crate) fn render_export_at(
        &self,
        profile_id: &ProfileId,
        token: &str,
        format: CookieExportFormat,
        selected_domains: Option<&[String]>,
        excluded_domains: Option<&[String]>,
        include_snapshot: bool,
        now: Instant,
    ) -> Option<(String, usize)> {
        let mut queue = self.exports.lock().unwrap_or_else(PoisonError::into_inner);
        Self::prune(&mut queue, now);
        let entry = queue
            .iter()
            .find(|e| e.token == token && &e.profile_id == profile_id)?;
        Some(
            entry
                .data
                .render(format, selected_domains, excluded_domains, include_snapshot),
        )
    }
}
