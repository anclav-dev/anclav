//! Host-side cookie import preview/commit and rich export (cookies + browser
//! and device snapshot). Keeps raw cookie values strictly on the host side and
//! redacts them in `Debug` output.

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use anclav_domain::{
    BrowserChange, BrowserDeviceSnapshot, COOKIE_DOMAINS_SUMMARY_MAX, CORES_MAX, Cookie, CookieDomainCount,
    CookieExportFormat, CookieImportFormat, ImportedFingerprint, ProfileId, Setting, WebGlPair,
    count_expired_cookies, exclude_cookies_by_domains, filter_cookies_by_domains, format_cookie_export,
    parse_cookie_import, summarize_cookie_domains_full,
};
use rand::Rng;

use crate::browser::BrowserService;
use crate::browser_data::{BROWSER_DATA_CLOSE_POLL, BROWSER_DATA_CLOSE_TIMEOUT};
use crate::error::AppError;
use crate::ports::{ImageCatalog, MachineRuntime, ProfileStore, RuntimeStatus};
use crate::staged_transfer::{snap_language, snap_os, snap_screen, snap_timezone};

/// Host-side parsed cookie import kept behind an opaque handle until commit.
#[derive(Clone)]
pub struct CookieImportPreview {
    pub format: CookieImportFormat,
    pub cookies: Vec<Cookie>,
    pub dropped_entries: usize,
    pub expired_count: usize,
    pub domains: Vec<CookieDomainCount>,
    pub omitted_domains: usize,
    pub fingerprint: Option<ImportedFingerprint>,
}

impl fmt::Debug for CookieImportPreview {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CookieImportPreview")
            .field("format", &self.format)
            .field("cookies", &self.cookies.len())
            .field("dropped_entries", &self.dropped_entries)
            .field("expired_count", &self.expired_count)
            .field("domains", &self.domains.len())
            .field("omitted_domains", &self.omitted_domains)
            .field("has_fingerprint", &self.fingerprint.is_some())
            .finish()
    }
}

/// Summary of what a confirmed cookie import applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitCookieImportOutcome {
    pub cookies: u32,
    pub dropped: usize,
    pub aligned_fields: Vec<String>,
}

/// Live cookie export snapshot kept behind an opaque handle until saved/copied.
#[derive(Clone)]
pub struct PreparedCookieExport {
    pub cookies: Vec<Cookie>,
    pub domains: Vec<CookieDomainCount>,
    pub omitted_domains: usize,
    pub snapshot: BrowserDeviceSnapshot,
}

impl fmt::Debug for PreparedCookieExport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PreparedCookieExport")
            .field("cookies", &self.cookies.len())
            .field("domains", &self.domains.len())
            .field("omitted_domains", &self.omitted_domains)
            .finish_non_exhaustive()
    }
}

impl PreparedCookieExport {
    /// Renders the chosen domains and format into text to save or copy, along
    /// with the exact number of exported cookies.
    pub fn render(
        &self,
        format: CookieExportFormat,
        selected_domains: Option<&[String]>,
        excluded_domains: Option<&[String]>,
        include_snapshot: bool,
    ) -> (String, usize) {
        let filtered = select_cookies(&self.cookies, selected_domains, excluded_domains);
        let snap = include_snapshot.then_some(&self.snapshot);
        (format_cookie_export(&filtered, format, snap), filtered.len())
    }
}

fn select_cookies(
    cookies: &[Cookie],
    selected_domains: Option<&[String]>,
    excluded_domains: Option<&[String]>,
) -> Vec<Cookie> {
    if let Some(excluded) = excluded_domains {
        exclude_cookies_by_domains(cookies, excluded)
    } else if let Some(selected) = selected_domains {
        filter_cookies_by_domains(cookies, selected)
    } else {
        cookies.to_vec()
    }
}

impl<S: ProfileStore, R: MachineRuntime, I: ImageCatalog> BrowserService<'_, S, R, I> {
    /// Parses a cookie file or structured session bundle safely on the host
    /// without touching the guest VM.
    pub fn preview_cookies(text: &str) -> Result<CookieImportPreview, AppError> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
        Self::preview_cookies_at(text, now)
    }

    pub fn preview_cookies_at(text: &str, now_unix_secs: i64) -> Result<CookieImportPreview, AppError> {
        let parsed = parse_cookie_import(text)?;
        let expired_count = count_expired_cookies(&parsed.cookies, now_unix_secs);
        let (domains, omitted_domains) =
            summarize_cookie_domains_full(&parsed.cookies, COOKIE_DOMAINS_SUMMARY_MAX);
        Ok(CookieImportPreview {
            format: parsed.format,
            cookies: parsed.cookies,
            dropped_entries: parsed.dropped,
            expired_count,
            domains,
            omitted_domains,
            fingerprint: parsed.fingerprint,
        })
    }

    /// Commits a previewed cookie import into the profile, optionally filtering
    /// by `selected_domains` or `excluded_domains`, closing an open browser
    /// first, and aligning the browser persona from included fingerprint metadata.
    #[allow(
        clippy::too_many_arguments,
        reason = "typed import options forwarded from desktop IPC"
    )]
    pub fn commit_cookie_import(
        &self,
        id: &ProfileId,
        preview: &CookieImportPreview,
        selected_domains: Option<&[String]>,
        excluded_domains: Option<&[String]>,
        apply_fingerprint: bool,
        close_browser_if_open: bool,
        rng: &mut impl Rng,
    ) -> Result<CommitCookieImportOutcome, AppError> {
        self.check(id)?;
        let to_import = select_cookies(&preview.cookies, selected_domains, excluded_domains);
        if close_browser_if_open && self.ready(id)? {
            self.close_and_wait(id, BROWSER_DATA_CLOSE_TIMEOUT, BROWSER_DATA_CLOSE_POLL)?;
        }
        let cookies = if to_import.is_empty() {
            0
        } else {
            self.import_cookie_list(id, to_import)?
        };
        let aligned_fields = if apply_fingerprint && let Some(fp) = &preview.fingerprint {
            self.apply_imported_fingerprint(id, fp, rng)?
        } else {
            Vec::new()
        };
        Ok(CommitCookieImportOutcome {
            cookies,
            dropped: preview.dropped_entries,
            aligned_fields,
        })
    }

    /// Builds a secret-free browser + device fingerprint snapshot from host
    /// config (works whether the VM is stopped or running).
    pub fn device_snapshot(
        &self,
        id: &ProfileId,
        rng: &mut impl Rng,
    ) -> Result<BrowserDeviceSnapshot, AppError> {
        let (profile, persona) = self.persona(id, rng)?;
        let running = matches!(self.runtime.status(id).ok(), Some(RuntimeStatus::Running { .. }));
        let exit = if running {
            self.exit_address_for(id, &profile.exit)
        } else {
            None
        };
        Ok(BrowserDeviceSnapshot::from_profile(
            &persona,
            &profile.device,
            &profile.resources,
            exit.as_ref(),
        ))
    }

    /// Loads live cookies (works while browser is open or closed) together with
    /// domain counts and the profile's browser + device snapshot.
    pub fn prepare_cookie_export(
        &self,
        id: &ProfileId,
        rng: &mut impl Rng,
    ) -> Result<PreparedCookieExport, AppError> {
        let cookies = self.export_raw_cookies(id)?;
        let (domains, omitted_domains) = summarize_cookie_domains_full(&cookies, COOKIE_DOMAINS_SUMMARY_MAX);
        let snapshot = self.device_snapshot(id, rng)?;
        Ok(PreparedCookieExport {
            cookies,
            domains,
            omitted_domains,
            snapshot,
        })
    }

    fn apply_imported_fingerprint(
        &self,
        id: &ProfileId,
        fp: &ImportedFingerprint,
        rng: &mut impl Rng,
    ) -> Result<Vec<String>, AppError> {
        let (profile, persona) = self.persona(id, rng)?;
        let mut active_os = persona.os();
        let mut aligned = Vec::new();

        if let Some(target_os) = snap_os(fp.os.as_deref(), fp.user_agent.as_deref())
            && target_os != active_os
            && self
                .change(id, BrowserChange::Os(Setting::Custom(target_os)), rng)
                .is_ok()
        {
            active_os = target_os;
            aligned.push("os".to_owned());
        }
        if let Some(tz) = fp.timezone.as_deref().and_then(snap_timezone)
            && self
                .change(id, BrowserChange::Timezone(Setting::Custom(tz)), rng)
                .is_ok()
        {
            aligned.push("timezone".to_owned());
        }
        if let Some(langs) = fp.locale.as_deref().and_then(snap_language)
            && self
                .change(id, BrowserChange::Languages(Setting::Custom(langs)), rng)
                .is_ok()
        {
            aligned.push("locale".to_owned());
        }
        if let Some(screen) = fp.screen.and_then(|s| snap_screen(active_os, s))
            && self.change(id, BrowserChange::Screen(screen), rng).is_ok()
        {
            aligned.push("screen".to_owned());
        }
        if let Some(raw_cores) = fp.cores.filter(|&c| c > 0) {
            let max_cores = profile.resources.cores.min(CORES_MAX);
            if max_cores > 0 {
                let clamped = raw_cores.clamp(1, max_cores);
                if self
                    .change(id, BrowserChange::Cores(Setting::Custom(clamped)), rng)
                    .is_ok()
                {
                    aligned.push("cores".to_owned());
                }
            }
        }
        if let (Some(vendor), Some(renderer)) = (&fp.webgl_vendor, &fp.webgl_renderer)
            && let Ok(pair) = WebGlPair::new(vendor, renderer)
            && pair.of(active_os)
            && self
                .change(id, BrowserChange::WebGl(Setting::Custom(pair)), rng)
                .is_ok()
        {
            aligned.push("webgl".to_owned());
        }
        Ok(aligned)
    }
}

#[cfg(test)]
#[path = "browser_cookies_tests.rs"]
mod tests;
