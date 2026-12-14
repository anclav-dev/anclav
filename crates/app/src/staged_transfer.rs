//! Staged local session-transfer types and pure fingerprint/domain helpers.
//! Never exposes raw cookie values in `Debug` output or domain summaries.

use std::collections::BTreeMap;
use std::fmt;
use std::fmt::Write as _;

use anclav_domain::{BrowserOs, LanguageTag, Languages, Timezone, screens_of, zone_place};
use rand::Rng;

use crate::browser_transfer::{DeviceHints, TransferCookie};

/// Maximum lifetime of a locally staged session transfer (15 minutes).
pub const STAGED_TRANSFER_TTL_SECS: u64 = 15 * 60;
/// Maximum number of pending staged transfers kept on disk at once.
pub const STAGED_TRANSFERS_MAX: usize = 16;
/// Length of a staged transfer identifier (128-bit lowercase hex).
pub const STAGED_TRANSFER_ID_HEX_LEN: usize = 32;
const TRANSFER_ID_BYTES: usize = STAGED_TRANSFER_ID_HEX_LEN / 2;

/// Legacy IANA timezone aliases occasionally reported by desktop browsers.
const TIMEZONE_ALIASES: &[(&str, &str)] = &[
    ("Asia/Calcutta", "Asia/Kolkata"),
    ("Asia/Katmandu", "Asia/Kathmandu"),
    ("Asia/Saigon", "Asia/Ho_Chi_Minh"),
    ("Europe/Kiev", "Europe/Kyiv"),
    ("US/Eastern", "America/New_York"),
    ("US/Central", "America/Chicago"),
    ("US/Mountain", "America/Denver"),
    ("US/Pacific", "America/Los_Angeles"),
];

/// Cookie name fragments that usually carry authentication or session state.
const AUTH_NAME_MARKERS: &[&str] = &[
    "auth", "sess", "token", "sid", "jwt", "login", "oauth", "csrf", "xsrf", "account", "user", "id_token",
];

/// Secret-free summary of cookies grouped by normalized domain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedDomainSummary {
    pub domain: String,
    pub cookie_count: usize,
    pub http_only_count: usize,
    pub secure_count: usize,
    pub auth_cookie_count: usize,
}

/// Locally staged browser session waiting for user review in the desktop app.
/// Redacts raw cookies in [`fmt::Debug`] so credentials never reach logs.
#[derive(Clone, PartialEq, Eq)]
pub struct StagedTransfer {
    pub id: String,
    pub created_at_unix: u64,
    pub source_url: Option<String>,
    pub domains: Vec<StagedDomainSummary>,
    pub cookies: Vec<TransferCookie>,
    pub hints: DeviceHints,
    pub preferred_profile_id: Option<String>,
}

impl fmt::Debug for StagedTransfer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StagedTransfer")
            .field("id", &self.id)
            .field("created_at_unix", &self.created_at_unix)
            .field("domains", &self.domains.len())
            .field("cookies", &self.cookies.len())
            .field("preferred_profile_id", &self.preferred_profile_id)
            .finish_non_exhaustive()
    }
}

/// Returns true iff `id` is a strict 32-char lowercase hex transfer identifier.
pub fn is_valid_transfer_id(id: &str) -> bool {
    id.len() == STAGED_TRANSFER_ID_HEX_LEN
        && id.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

/// Draws a 128-bit CSPRNG lowercase hex identifier for a staged transfer.
pub fn generate_transfer_id(rng: &mut impl Rng) -> String {
    let mut bytes = [0u8; TRANSFER_ID_BYTES];
    rng.fill_bytes(&mut bytes);
    let mut out = String::with_capacity(STAGED_TRANSFER_ID_HEX_LEN);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Returns true once a staged transfer has passed its 15-minute TTL.
pub const fn is_staged_expired(created_at_unix: u64, now_unix: u64) -> bool {
    now_unix.saturating_sub(created_at_unix) >= STAGED_TRANSFER_TTL_SECS
}

/// Normalizes a cookie domain for grouping and domain selection matching.
pub fn normalize_domain_label(domain: &str) -> String {
    domain.trim().trim_matches('.').to_ascii_lowercase()
}

/// Groups cookies by normalized domain into secret-free summaries sorted by count desc.
pub fn summarize_staged_domains(cookies: &[TransferCookie]) -> Vec<StagedDomainSummary> {
    let mut groups: BTreeMap<String, StagedDomainSummary> = BTreeMap::new();
    for cookie in cookies {
        let domain = normalize_domain_label(&cookie.domain);
        if domain.is_empty() {
            continue;
        }
        let entry = groups
            .entry(domain.clone())
            .or_insert_with(|| StagedDomainSummary {
                domain,
                cookie_count: 0,
                http_only_count: 0,
                secure_count: 0,
                auth_cookie_count: 0,
            });
        entry.cookie_count += 1;
        if cookie.http_only {
            entry.http_only_count += 1;
        }
        if cookie.secure {
            entry.secure_count += 1;
        }
        if is_likely_auth_cookie(cookie) {
            entry.auth_cookie_count += 1;
        }
    }
    let mut list: Vec<StagedDomainSummary> = groups.into_values().collect();
    list.sort_by(|a, b| {
        b.cookie_count
            .cmp(&a.cookie_count)
            .then_with(|| a.domain.cmp(&b.domain))
    });
    list
}

fn is_likely_auth_cookie(cookie: &TransferCookie) -> bool {
    if cookie.http_only {
        return true;
    }
    let lower = cookie.name.to_ascii_lowercase();
    AUTH_NAME_MARKERS.iter().any(|marker| lower.contains(marker))
}

/// Filters `cookies` to those matching an exact normalized domain in `selected_domains`.
pub fn filter_cookies_for_domains(
    cookies: &[TransferCookie],
    selected_domains: &[String],
) -> Vec<TransferCookie> {
    let wanted: Vec<String> = selected_domains
        .iter()
        .map(|d| normalize_domain_label(d))
        .filter(|d| !d.is_empty())
        .collect();
    if wanted.is_empty() {
        return Vec::new();
    }
    cookies
        .iter()
        .filter(|c| {
            let domain = normalize_domain_label(&c.domain);
            wanted.contains(&domain)
        })
        .cloned()
        .collect()
}

/// Maps an OS hint or user-agent string to a supported [`BrowserOs`].
pub fn snap_os(raw_os: Option<&str>, user_agent: Option<&str>) -> Option<BrowserOs> {
    for candidate in [raw_os, user_agent].into_iter().flatten() {
        let lower = candidate.trim().to_ascii_lowercase();
        if lower.is_empty() {
            continue;
        }
        if lower.contains("mac") || lower.contains("darwin") {
            return Some(BrowserOs::MacOs);
        }
        if lower.contains("win") {
            return Some(BrowserOs::Windows);
        }
        if lower.contains("linux") || lower.contains("x11") {
            return Some(BrowserOs::Linux);
        }
    }
    None
}

/// Validates and normalizes an IANA timezone name against the guest image's
/// known timezone table.
pub fn snap_timezone(raw: &str) -> Option<Timezone> {
    let trimmed = raw.trim();
    let canonical = TIMEZONE_ALIASES
        .iter()
        .find_map(|&(alias, target)| (alias == trimmed).then_some(target))
        .unwrap_or(trimmed);
    Timezone::try_from(canonical).ok().filter(Timezone::is_known)
}

/// Normalizes a BCP-47 language tag (e.g. `en-US`, `ru_RU`, `zh-Hans-CN`, `de`)
/// into a supported browser [`Languages`] list.
pub fn snap_language(raw: &str) -> Option<Languages> {
    let normalized = raw.trim().replace('_', "-");
    let mut parts = normalized.split('-').filter(|p| !p.is_empty());
    let lang = parts.next()?.to_ascii_lowercase();
    let region = parts
        .find(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_alphabetic()))
        .map(str::to_ascii_uppercase);

    if let Some(reg) = region
        && let Ok(full) = LanguageTag::try_from(format!("{lang}-{reg}"))
    {
        let mut list = vec![full];
        if let Ok(base) = LanguageTag::try_from(lang.clone()) {
            list.push(base);
        }
        return Languages::try_from(list).ok();
    }

    let base = LanguageTag::try_from(lang).ok()?;
    Languages::try_from(vec![base]).ok()
}

/// Snaps a reported screen size to the nearest preset supported for `os`.
pub fn snap_screen(os: BrowserOs, raw: (u16, u16)) -> Option<(u16, u16)> {
    if raw.0 == 0 || raw.1 == 0 {
        return None;
    }
    screens_of(os)
        .into_iter()
        .min_by_key(|&(w, h, _)| {
            let dw = i64::from(w) - i64::from(raw.0);
            let dh = i64::from(h) - i64::from(raw.1);
            dw * dw + dh * dh
        })
        .map(|(w, h, _)| (w, h))
}

/// Infers an ISO-3166 alpha-2 country code from the source browser's timezone
/// (or BCP-47 language region fallback) with zero network requests.
pub fn inferred_country(hints: &DeviceHints) -> Option<String> {
    if let Some(tz) = hints.timezone.as_deref().and_then(snap_timezone)
        && let Some((cc, _)) = zone_place(tz.as_str())
    {
        return Some(cc.to_owned());
    }
    let langs = hints.language.as_deref().and_then(snap_language)?;
    let (_, region) = langs.tags().first()?.parts();
    region.map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use anclav_domain::SameSite;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    fn cookie(domain: &str, name: &str, http_only: bool, secure: bool) -> TransferCookie {
        TransferCookie {
            domain: domain.to_owned(),
            host_only: !domain.starts_with('.'),
            path: "/".to_owned(),
            name: name.to_owned(),
            value: "top-secret-cookie-value".to_owned(),
            expiry: None,
            session: true,
            secure,
            http_only,
            same_site: SameSite::Lax,
        }
    }

    #[test]
    fn generates_valid_ids_and_rejects_traversal() {
        let mut rng = StdRng::seed_from_u64(11);
        let id = generate_transfer_id(&mut rng);
        assert!(is_valid_transfer_id(&id));
        assert!(!is_valid_transfer_id("../etc/passwd"));
        assert!(!is_valid_transfer_id(&id.to_ascii_uppercase()));
        assert!(!is_valid_transfer_id("short"));
    }

    #[test]
    fn debug_redacts_cookie_values_and_summarizes_domains() {
        let cookies = vec![
            cookie(".claude.ai", "sessionKey", true, true),
            cookie("claude.ai", "prefs", false, true),
            cookie(".accounts.google.com", "auth_token", false, true),
        ];
        let domains = summarize_staged_domains(&cookies);
        assert_eq!(domains.len(), 2);
        assert_eq!(domains[0].domain, "claude.ai");
        assert_eq!(domains[0].cookie_count, 2);
        assert_eq!(domains[0].http_only_count, 1);
        assert_eq!(domains[0].auth_cookie_count, 1);
        assert_eq!(domains[1].domain, "accounts.google.com");
        assert_eq!(domains[1].auth_cookie_count, 1);

        let staged = StagedTransfer {
            id: "a".repeat(STAGED_TRANSFER_ID_HEX_LEN),
            created_at_unix: 100,
            source_url: Some("https://claude.ai".to_owned()),
            domains,
            cookies: cookies.clone(),
            hints: DeviceHints::default(),
            preferred_profile_id: None,
        };
        let rendered = format!("{staged:?}");
        assert!(!rendered.contains("top-secret-cookie-value"));
        assert!(!rendered.contains("sessionKey"));

        let filtered = filter_cookies_for_domains(&cookies, &["claude.ai".to_owned()]);
        assert_eq!(filtered.len(), 2);
    }

    #[test]
    fn filter_cookies_for_domains_matches_exact_domains_and_excludes_unchecked_subdomains() {
        let cookies = vec![
            cookie(".google.com", "NID", false, true),
            cookie("google.com", "CONSENT", false, true),
            cookie("accounts.google.com", "SID", true, true),
            cookie(".accounts.google.com", "HSID", true, true),
        ];
        // Parent checked, subdomain unchecked -> subdomain cookies must stay excluded.
        let parent_only = filter_cookies_for_domains(&cookies, &["google.com".to_owned()]);
        assert_eq!(parent_only.len(), 2);
        assert!(
            parent_only
                .iter()
                .all(|c| normalize_domain_label(&c.domain) == "google.com")
        );

        // Bare TLD never matches anything.
        assert!(filter_cookies_for_domains(&cookies, &["com".to_owned()]).is_empty());
    }

    #[test]
    fn snaps_os_and_infers_country_offline() {
        assert_eq!(snap_os(Some("macos"), None), Some(BrowserOs::MacOs));
        assert_eq!(
            snap_os(None, Some("Mozilla/5.0 (Windows NT 10.0; Win64; x64)")),
            Some(BrowserOs::Windows)
        );
        assert_eq!(snap_os(Some("linux"), None), Some(BrowserOs::Linux));
        assert_eq!(
            inferred_country(&DeviceHints {
                timezone: Some("Europe/Berlin".to_owned()),
                ..DeviceHints::default()
            })
            .as_deref(),
            Some("DE")
        );
        assert_eq!(
            inferred_country(&DeviceHints {
                timezone: Some("UTC".to_owned()),
                language: Some("en-US".to_owned()),
                ..DeviceHints::default()
            })
            .as_deref(),
            Some("US")
        );
        assert!(is_staged_expired(100, 100 + STAGED_TRANSFER_TTL_SECS));
        assert!(!is_staged_expired(100, 100 + STAGED_TRANSFER_TTL_SECS - 1));
    }
}
