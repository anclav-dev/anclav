//! 1-click browser session transfer from a local browser extension over native
//! messaging: validates cookies, target URL and optional device hints, gently
//! closes the profile's browser if open, aligns supported fingerprint fields,
//! imports cookies through [`BrowserService::import_cookies`], and optionally
//! opens the target page.

use std::fmt;
use std::time::{Duration, Instant};

use anclav_domain::{
    BrowserChange, BrowserPage, BrowserUrl, CORES_MAX, Cookie, CookieFormat, ProfileId, SameSite, Setting,
    cookie_file,
};
use rand::Rng;
use thiserror::Error;

use crate::browser::BrowserService;
use crate::error::AppError;
use crate::ports::{ImageCatalog, MachineRuntime, ProfileStore};
use crate::staged_transfer::{snap_language, snap_os, snap_screen, snap_timezone};

/// Maximum number of cookies accepted in one session transfer.
pub const TRANSFER_COOKIES_MAX: usize = 500;
/// Maximum total payload size (in bytes) accepted in one session transfer (1 MiB).
pub const TRANSFER_PAYLOAD_BYTES_MAX: usize = 1 << 20;
/// How long to wait for a running profile browser to close before importing cookies.
const BROWSER_CLOSE_TIMEOUT: Duration = Duration::from_secs(15);
/// Interval between status polls while waiting for the browser to close.
const BROWSER_CLOSE_POLL: Duration = Duration::from_millis(50);

/// Honest note always attached to a transfer result so expectations stay clear.
pub const ENGINE_AND_EXIT_NOTE: &str =
    "The profile uses its own exit IP and Firefox engine; some sites may still ask to sign in again.";

/// Why a session transfer request was refused before or during execution.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum TransferError {
    #[error("target URL must be a plain http:// or https:// address")]
    InvalidUrl,
    #[error("too many cookies in transfer (maximum {TRANSFER_COOKIES_MAX})")]
    TooManyCookies,
    #[error("transfer payload exceeds {} MiB", TRANSFER_PAYLOAD_BYTES_MAX >> 20)]
    PayloadTooLarge,
    #[error("transfer contains an invalid cookie")]
    InvalidCookie,
    #[error("the profile's browser did not close in time for cookie import")]
    BrowserCloseTimedOut,
}

/// One cookie coming from a browser extension's `cookies.getAll` API.
/// Values are redacted in [`fmt::Debug`] so credentials never appear in logs.
#[derive(Clone, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "cookie flags mirror the WebExtensions cookies.Cookie schema"
)]
pub struct TransferCookie {
    pub domain: String,
    pub host_only: bool,
    pub path: String,
    pub name: String,
    pub value: String,
    /// Seconds since Unix epoch; ignored when `session` is true.
    pub expiry: Option<i64>,
    pub session: bool,
    pub secure: bool,
    pub http_only: bool,
    pub same_site: SameSite,
}

impl fmt::Debug for TransferCookie {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TransferCookie(***)")
    }
}

/// Optional basic device hints from the source browser for fingerprint alignment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceHints {
    pub language: Option<String>,
    pub timezone: Option<String>,
    pub screen: Option<(u16, u16)>,
    pub cores: Option<u8>,
    pub os: Option<String>,
    pub user_agent: Option<String>,
}

/// Typed request to transfer a signed-in browser session into a profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionTransferRequest {
    pub profile_id: ProfileId,
    pub url: Option<String>,
    pub cookies: Vec<TransferCookie>,
    pub hints: Option<DeviceHints>,
    pub align_fingerprint: bool,
}

/// Summary of what a session transfer changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionTransferResult {
    pub imported_cookies: usize,
    pub aligned_fields: Vec<String>,
    pub opened_url: bool,
    pub warnings: Vec<String>,
}

/// Coordinates fingerprint alignment, closing an open browser, importing cookies
/// through [`BrowserService`], and opening the transferred page.
#[derive(Debug)]
pub struct BrowserTransferService<'a, S, R, I> {
    browser: BrowserService<'a, S, R, I>,
    close_timeout: Duration,
    close_poll: Duration,
}

impl<'a, S: ProfileStore, R: MachineRuntime, I: ImageCatalog> BrowserTransferService<'a, S, R, I> {
    pub fn new(browser: BrowserService<'a, S, R, I>) -> Self {
        Self {
            browser,
            close_timeout: BROWSER_CLOSE_TIMEOUT,
            close_poll: BROWSER_CLOSE_POLL,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_close_timing(mut self, timeout: Duration, poll: Duration) -> Self {
        self.close_timeout = timeout;
        self.close_poll = poll;
        self
    }

    /// Validates `request`, aligns supported fingerprint fields if asked, closes
    /// an open browser cleanly, imports cookies, and opens the target URL.
    pub fn transfer(
        &self,
        request: &SessionTransferRequest,
        rng: &mut impl Rng,
    ) -> Result<SessionTransferResult, AppError> {
        let (target_url, cookies) =
            validate_transfer_parts(request.url.as_deref(), &request.cookies, request.hints.as_ref())?;

        self.browser.check(&request.profile_id)?;
        let browser_open = self.browser.ready(&request.profile_id)?;

        let mut warnings = Vec::new();
        let mut aligned_fields = Vec::new();

        if browser_open {
            self.close_and_wait(&request.profile_id)?;
        }

        let imported_cookies = if cookies.is_empty() {
            warnings.push("No cookies were provided for transfer.".to_owned());
            0
        } else {
            let json = cookie_file(&cookies, CookieFormat::Json);
            let done = self.browser.import_cookies(&request.profile_id, &json)?;
            done.cookies as usize
        };

        if request.align_fingerprint
            && let Some(hints) = &request.hints
        {
            self.align_hints(
                &request.profile_id,
                hints,
                &mut aligned_fields,
                &mut warnings,
                rng,
            )?;
        }

        let opened_url = if let Some(url) = target_url {
            self.browser
                .open(&request.profile_id, Some(BrowserPage::Web(url)), rng)?;
            true
        } else {
            false
        };

        warnings.push(ENGINE_AND_EXIT_NOTE.to_owned());

        Ok(SessionTransferResult {
            imported_cookies,
            aligned_fields,
            opened_url,
            warnings,
        })
    }

    fn close_and_wait(&self, id: &ProfileId) -> Result<(), AppError> {
        self.browser.close(id)?;
        let start = Instant::now();
        while self.browser.ready(id)? {
            if start.elapsed() >= self.close_timeout {
                return Err(TransferError::BrowserCloseTimedOut.into());
            }
            std::thread::sleep(self.close_poll);
        }
        Ok(())
    }

    fn align_hints(
        &self,
        id: &ProfileId,
        hints: &DeviceHints,
        aligned: &mut Vec<String>,
        warnings: &mut Vec<String>,
        rng: &mut impl Rng,
    ) -> Result<(), AppError> {
        let (profile, persona) = self.browser.persona(id, rng)?;
        let mut active_os = persona.os();
        if let Some(target_os) = snap_os(hints.os.as_deref(), hints.user_agent.as_deref())
            && target_os != active_os
        {
            match self
                .browser
                .change(id, BrowserChange::Os(Setting::Custom(target_os)), rng)
            {
                Ok(_) => {
                    active_os = target_os;
                    aligned.push("os".to_owned());
                }
                Err(_) => {
                    warnings.push("Skipped OS alignment because the profile could not switch OS.".to_owned());
                }
            }
        }
        if let Some(raw_tz) = hints.timezone.as_deref() {
            match snap_timezone(raw_tz) {
                Some(tz) => {
                    self.browser
                        .change(id, BrowserChange::Timezone(Setting::Custom(tz)), rng)?;
                    aligned.push("timezone".to_owned());
                }
                None => warnings.push("Skipped unsupported timezone hint.".to_owned()),
            }
        }
        if let Some(raw_lang) = hints.language.as_deref() {
            match snap_language(raw_lang) {
                Some(langs) => {
                    self.browser
                        .change(id, BrowserChange::Languages(Setting::Custom(langs)), rng)?;
                    aligned.push("language".to_owned());
                }
                None => warnings.push("Skipped unsupported language hint.".to_owned()),
            }
        }
        if let Some(raw_screen) = hints.screen {
            match snap_screen(active_os, raw_screen) {
                Some(screen) => {
                    self.browser.change(id, BrowserChange::Screen(screen), rng)?;
                    aligned.push("screen".to_owned());
                }
                None => warnings.push("Skipped invalid screen hint.".to_owned()),
            }
        }
        if let Some(raw_cores) = hints.cores {
            let max_cores = profile.resources.cores.min(CORES_MAX);
            if raw_cores == 0 || max_cores == 0 {
                warnings.push("Skipped invalid CPU core count hint.".to_owned());
            } else {
                let clamped = raw_cores.clamp(1, max_cores);
                self.browser
                    .change(id, BrowserChange::Cores(Setting::Custom(clamped)), rng)?;
                aligned.push("cores".to_owned());
            }
        }
        Ok(())
    }
}

/// Validates transfer URL, cookie count/schema, and total payload size cap.
pub fn validate_transfer_parts(
    url: Option<&str>,
    cookies: &[TransferCookie],
    hints: Option<&DeviceHints>,
) -> Result<(Option<BrowserUrl>, Vec<Cookie>), TransferError> {
    let target_url = validate_url(url)?;
    let validated = validate_cookies(url, cookies, hints)?;
    Ok((target_url, validated))
}

fn validate_url(url: Option<&str>) -> Result<Option<BrowserUrl>, TransferError> {
    url.map(|raw| BrowserUrl::try_from(raw.to_owned()).map_err(|_| TransferError::InvalidUrl))
        .transpose()
}

fn validate_cookies(
    url: Option<&str>,
    cookies: &[TransferCookie],
    hints: Option<&DeviceHints>,
) -> Result<Vec<Cookie>, TransferError> {
    if cookies.len() > TRANSFER_COOKIES_MAX {
        return Err(TransferError::TooManyCookies);
    }
    if payload_bytes(url, cookies, hints) > TRANSFER_PAYLOAD_BYTES_MAX {
        return Err(TransferError::PayloadTooLarge);
    }
    let mut validated = Vec::with_capacity(cookies.len());
    for raw in cookies {
        let host = normalize_cookie_host(&raw.domain, raw.host_only)?;
        let expiry = if raw.session { None } else { raw.expiry };
        let cookie = Cookie::new(
            &host,
            &raw.path,
            &raw.name,
            &raw.value,
            expiry,
            raw.secure,
            raw.http_only,
            raw.same_site,
        )
        .map_err(|_| TransferError::InvalidCookie)?;
        validated.push(cookie);
    }
    Ok(validated)
}

fn payload_bytes(url: Option<&str>, cookies: &[TransferCookie], hints: Option<&DeviceHints>) -> usize {
    let mut total = url.map_or(0, str::len);
    if let Some(hints) = hints {
        total = total
            .saturating_add(hints.language.as_ref().map_or(0, String::len))
            .saturating_add(hints.timezone.as_ref().map_or(0, String::len))
            .saturating_add(hints.os.as_ref().map_or(0, String::len))
            .saturating_add(hints.user_agent.as_ref().map_or(0, String::len));
    }
    for c in cookies {
        total = total
            .saturating_add(c.domain.len())
            .saturating_add(c.path.len())
            .saturating_add(c.name.len())
            .saturating_add(c.value.len());
    }
    total
}

fn normalize_cookie_host(domain: &str, host_only: bool) -> Result<String, TransferError> {
    if domain.is_empty() || domain.chars().any(char::is_control) {
        return Err(TransferError::InvalidCookie);
    }
    let trimmed = domain.strip_prefix('.').unwrap_or(domain);
    if trimmed.is_empty() || trimmed.starts_with('.') || trimmed.ends_with('.') || trimmed.contains("..") {
        return Err(TransferError::InvalidCookie);
    }
    if host_only {
        Ok(trimmed.to_owned())
    } else {
        Ok(format!(".{trimmed}"))
    }
}

#[cfg(test)]
#[path = "browser_transfer_tests.rs"]
mod tests;
