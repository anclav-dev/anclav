//! Structured cookie export/import bundles, domain summaries, and non-secret
//! browser + device fingerprint snapshots. Pure domain logic (no I/O, no clock).

use std::collections::{BTreeMap, HashSet};
use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::device::Device;
use crate::exit_address::ExitAddress;
use crate::resources::Resources;

use super::cookies::{COOKIE_BYTES_MAX, Cookie, CookieFileError, parse_cookies};
use super::persona::BrowserPersona;
use super::settings::BrowserOs;

#[path = "cookie_bundle_json.rs"]
mod json_codec;

pub use json_codec::{format_cookie_export, format_device_snapshot_json};

/// Schema version of exported anclav browser session bundles.
pub const SESSION_BUNDLE_VERSION: u32 = 1;
/// Maximum number of distinct domains returned in a cookie summary list.
pub const COOKIE_DOMAINS_SUMMARY_MAX: usize = 500;

/// Export formats supported by the rich cookie export dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CookieExportFormat {
    Json,
    Netscape,
    Bundle,
}

/// Detected format of an imported cookie file or session bundle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CookieImportFormat {
    Json,
    Netscape,
    SessionBundle,
}

/// Count of cookies belonging to one normalized domain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CookieDomainCount {
    pub domain: String,
    pub count: usize,
}

/// Non-secret resolved browser and device fingerprint snapshot of a profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserDeviceSnapshot {
    pub os: String,
    pub user_agent: String,
    pub screen: (u16, u16),
    pub avail_screen: (u16, u16),
    pub timezone: String,
    pub locale: String,
    pub languages: Vec<String>,
    pub cores: u8,
    pub webgl_vendor: Option<String>,
    pub webgl_renderer: Option<String>,
    pub hostname: String,
    pub arch: String,
    pub exit_country: Option<String>,
}

impl BrowserDeviceSnapshot {
    /// Builds a secret-free snapshot from the profile's resolved persona,
    /// device config, resources, and optional live exit address.
    pub fn from_profile(
        persona: &BrowserPersona,
        device: &Device,
        resources: &Resources,
        exit: Option<&ExitAddress>,
    ) -> Self {
        let resolved = persona.resolve(device, resources, exit);
        let geometry = persona.geometry();
        let str_key = |k: &str| resolved.config.get(k).and_then(Value::as_str).map(str::to_owned);
        let os = match persona.os() {
            BrowserOs::Linux => "linux",
            BrowserOs::Windows => "windows",
            BrowserOs::MacOs => "macos",
        }
        .to_owned();
        let languages: Vec<String> = resolved
            .config
            .get("navigator.languages")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
            .unwrap_or_default();
        let locale = str_key("navigator.language")
            .or_else(|| languages.first().cloned())
            .unwrap_or_else(|| device.locale.as_str().to_owned());
        let timezone = str_key("timezone").unwrap_or_else(|| device.timezone.as_str().to_owned());
        let cores = resolved
            .config
            .get("navigator.hardwareConcurrency")
            .and_then(Value::as_u64)
            .and_then(|n| u8::try_from(n).ok())
            .unwrap_or(resources.cores);
        let arch = match str_key("cpu:arch").as_deref() {
            Some("x86") => "x86_64",
            _ => "arm64",
        }
        .to_owned();
        let exit_country = match exit {
            Some(ExitAddress::Found {
                country: Some(cc), ..
            }) => Some(cc.clone()),
            _ => None,
        };
        Self {
            os,
            user_agent: str_key("navigator.userAgent").unwrap_or_default(),
            screen: geometry.screen,
            avail_screen: geometry.avail,
            timezone,
            locale,
            languages,
            cores,
            webgl_vendor: str_key("webGl:vendor"),
            webgl_renderer: str_key("webGl:renderer"),
            hostname: device.hostname.as_str().to_owned(),
            arch,
            exit_country,
        }
    }
}

/// Optional browser/device metadata carried inside an imported session bundle.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedFingerprint {
    pub os: Option<String>,
    pub user_agent: Option<String>,
    pub screen: Option<(u16, u16)>,
    pub timezone: Option<String>,
    pub locale: Option<String>,
    pub cores: Option<u8>,
    pub webgl_vendor: Option<String>,
    pub webgl_renderer: Option<String>,
    pub exit_country: Option<String>,
}

impl ImportedFingerprint {
    pub const fn is_empty(&self) -> bool {
        self.os.is_none()
            && self.user_agent.is_none()
            && self.screen.is_none()
            && self.timezone.is_none()
            && self.locale.is_none()
            && self.cores.is_none()
            && self.webgl_vendor.is_none()
            && self.webgl_renderer.is_none()
            && self.exit_country.is_none()
    }
}

/// Result of parsing a cookie file or structured session bundle.
/// Raw cookies are redacted in [`fmt::Debug`].
#[derive(Clone, PartialEq, Eq)]
pub struct ParsedCookieImport {
    pub format: CookieImportFormat,
    pub cookies: Vec<Cookie>,
    pub dropped: usize,
    pub fingerprint: Option<ImportedFingerprint>,
}

impl fmt::Debug for ParsedCookieImport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ParsedCookieImport")
            .field("format", &self.format)
            .field("cookies", &self.cookies.len())
            .field("dropped", &self.dropped)
            .field("has_fingerprint", &self.fingerprint.is_some())
            .finish()
    }
}

/// Normalizes a cookie host for grouping and domain filtering.
pub fn normalize_cookie_domain(host: &str) -> String {
    host.trim().trim_matches('.').to_ascii_lowercase()
}

/// Groups cookies by normalized domain, sorted by count descending then domain
/// ascending, capped to `cap` entries.
pub fn summarize_cookie_domains(cookies: &[Cookie], cap: usize) -> Vec<CookieDomainCount> {
    summarize_cookie_domains_full(cookies, cap).0
}

/// Like [`summarize_cookie_domains`], also returning how many distinct domains
/// were omitted beyond `cap`.
pub fn summarize_cookie_domains_full(cookies: &[Cookie], cap: usize) -> (Vec<CookieDomainCount>, usize) {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for cookie in cookies {
        let domain = normalize_cookie_domain(cookie.host());
        if !domain.is_empty() {
            *counts.entry(domain).or_insert(0) += 1;
        }
    }
    let total = counts.len();
    let mut list: Vec<CookieDomainCount> = counts
        .into_iter()
        .map(|(domain, count)| CookieDomainCount { domain, count })
        .collect();
    list.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.domain.cmp(&b.domain)));
    list.truncate(cap);
    let omitted = total.saturating_sub(list.len());
    (list, omitted)
}

/// Filters `cookies` to those matching an exact normalized domain in `selected`.
pub fn filter_cookies_by_domains(cookies: &[Cookie], selected: &[String]) -> Vec<Cookie> {
    let wanted = domain_set(selected);
    if wanted.is_empty() {
        return Vec::new();
    }
    cookies
        .iter()
        .filter(|c| wanted.contains(&normalize_cookie_domain(c.host())))
        .cloned()
        .collect()
}

/// Filters `cookies` by excluding every exact normalized domain in `excluded`,
/// keeping all remaining domains (including domains beyond the UI preview cap).
pub fn exclude_cookies_by_domains(cookies: &[Cookie], excluded: &[String]) -> Vec<Cookie> {
    let dropped = domain_set(excluded);
    if dropped.is_empty() {
        return cookies.to_vec();
    }
    cookies
        .iter()
        .filter(|c| !dropped.contains(&normalize_cookie_domain(c.host())))
        .cloned()
        .collect()
}

fn domain_set(domains: &[String]) -> HashSet<String> {
    domains
        .iter()
        .map(|d| normalize_cookie_domain(d))
        .filter(|d| !d.is_empty())
        .collect()
}

/// Counts non-session cookies whose expiry timestamp is before `now_unix_secs`.
pub fn count_expired_cookies(cookies: &[Cookie], now_unix_secs: i64) -> usize {
    cookies
        .iter()
        .filter(|c| c.expiry().is_some_and(|exp| exp > 0 && exp < now_unix_secs))
        .count()
}

/// Parses a cookie JSON array, Netscape `cookies.txt`, or structured session
/// bundle JSON (`{ version, cookies, browser, device }` / extension `hints`).
pub fn parse_cookie_import(text: &str) -> Result<ParsedCookieImport, CookieFileError> {
    if text.len() > COOKIE_BYTES_MAX {
        return Err(CookieFileError::TooLarge);
    }
    let parsed = parse_cookies(text)?;
    let trimmed = text.trim_start_matches('\u{feff}').trim_start();
    if !trimmed.starts_with('{') {
        let format = if trimmed.starts_with('[') {
            CookieImportFormat::Json
        } else {
            CookieImportFormat::Netscape
        };
        return Ok(ParsedCookieImport {
            format,
            cookies: parsed.list,
            dropped: parsed.dropped,
            fingerprint: None,
        });
    }
    let value: Value = serde_json::from_str(trimmed).map_err(|_| CookieFileError::NotCookies)?;
    let fingerprint = json_codec::extract_fingerprint(&value);
    let is_bundle = fingerprint.is_some()
        || value.get("browser").is_some()
        || value.get("device").is_some()
        || value.get("hints").is_some()
        || value.get("version").is_some();
    Ok(ParsedCookieImport {
        format: if is_bundle {
            CookieImportFormat::SessionBundle
        } else {
            CookieImportFormat::Json
        },
        cookies: parsed.list,
        dropped: parsed.dropped,
        fingerprint,
    })
}

#[cfg(test)]
#[path = "cookie_bundle_tests.rs"]
mod tests;
