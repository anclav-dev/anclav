//! Redacted DTO views and pure comparison/profile-snapshot helpers for Session Transfer v2.
//! Raw cookie values and cookie names are never serialized to the frontend.

use std::collections::HashSet;

use anclav_app::{
    MachineRuntime, RuntimeStatus, STAGED_TRANSFER_TTL_SECS, SessionTransferResult, StagedDomainSummary,
    StagedTransfer, inferred_country,
};
use anclav_domain::{
    BrowserOs, ExitAddress, LanguageTag, Location, PROFILE_NAME_MAX, Profile, PublicExit, SCREENS,
};
use serde::Serialize;

use crate::core::Core;
use crate::profile_rows::PublishBatch;
use crate::views::{self, BrowserCap, ProfileState};

/// Compact summary shown in the header pending-transfer pill and Transfer Account dialog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingTransferSummaryView {
    pub id: String,
    pub source_url: Option<String>,
    pub primary_domain: Option<String>,
    pub cookie_count: usize,
    pub domain_count: usize,
    pub created_at_unix: u64,
    pub expires_at_unix: u64,
    pub preferred_profile_id: Option<String>,
}

/// Per-domain counts without raw cookie names or values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingDomainView {
    pub domain: String,
    pub cookie_count: usize,
    pub http_only_count: usize,
    pub secure_count: usize,
    pub auth_cookie_count: usize,
}

/// Source browser fingerprint hints detected locally by the extension.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferHintsView {
    pub os: Option<String>,
    pub language: Option<String>,
    pub timezone: Option<String>,
    pub screen: Option<(u16, u16)>,
    pub cores: Option<u8>,
    pub user_agent: Option<String>,
    pub inferred_country: Option<String>,
}

/// Secret-free snapshot of one profile for instant side-by-side comparison on the review screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferProfileSnapshotView {
    pub id: String,
    pub name: String,
    pub state: ProfileState,
    pub location: &'static str,
    pub has_browser: bool,
    pub browser_cap: BrowserCap,
    pub persona_enabled: bool,
    pub exit_kind: &'static str,
    pub exit_country: Option<String>,
    pub exit_label: Option<String>,
    pub os: &'static str,
    pub screen: (u16, u16),
    pub language: String,
    pub timezone: String,
}

/// Full redacted view of a staged transfer plus target profile snapshots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingTransferView {
    pub id: String,
    pub source_url: Option<String>,
    pub primary_domain: Option<String>,
    pub created_at_unix: u64,
    pub expires_at_unix: u64,
    pub preferred_profile_id: Option<String>,
    pub total_cookies: usize,
    pub domains: Vec<PendingDomainView>,
    pub hints: TransferHintsView,
    pub profiles: Vec<TransferProfileSnapshotView>,
}

/// Outcome returned after applying a staged transfer into a profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferResultView {
    pub imported_cookies: usize,
    pub aligned_fields: Vec<String>,
    pub opened_url: bool,
    pub warnings: Vec<String>,
}

/// Outcome returned after creating and booting a new matched profile for a staged transfer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateFromTransferResultView {
    pub profile_id: String,
    pub profile_name: String,
    pub transfer_id: String,
    pub start_error: Option<String>,
}

pub fn primary_domain_of(staged: &StagedTransfer) -> Option<String> {
    if let Some(url) = staged.source_url.as_deref()
        && let Some(host) = extract_url_host(url)
    {
        return Some(host);
    }
    staged.domains.first().map(|d| d.domain.clone())
}

fn extract_url_host(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?;
    let without_port = if host.starts_with('[') {
        host.split(']').next()?.trim_start_matches('[')
    } else {
        host.split(':').next()?
    };
    let clean = without_port.trim().trim_matches('.').to_ascii_lowercase();
    (!clean.is_empty()).then_some(clean)
}

pub fn summary_view(staged: &StagedTransfer) -> PendingTransferSummaryView {
    PendingTransferSummaryView {
        id: staged.id.clone(),
        source_url: staged.source_url.clone(),
        primary_domain: primary_domain_of(staged),
        cookie_count: staged.cookies.len(),
        domain_count: staged.domains.len(),
        created_at_unix: staged.created_at_unix,
        expires_at_unix: staged.created_at_unix.saturating_add(STAGED_TRANSFER_TTL_SECS),
        preferred_profile_id: staged.preferred_profile_id.clone(),
    }
}

pub fn detail_view(
    staged: &StagedTransfer,
    profiles: Vec<TransferProfileSnapshotView>,
) -> PendingTransferView {
    let inferred = inferred_country(&staged.hints);
    PendingTransferView {
        id: staged.id.clone(),
        source_url: staged.source_url.clone(),
        primary_domain: primary_domain_of(staged),
        created_at_unix: staged.created_at_unix,
        expires_at_unix: staged.created_at_unix.saturating_add(STAGED_TRANSFER_TTL_SECS),
        preferred_profile_id: staged.preferred_profile_id.clone(),
        total_cookies: staged.cookies.len(),
        domains: staged.domains.iter().map(domain_view).collect(),
        hints: TransferHintsView {
            os: staged.hints.os.clone(),
            language: staged.hints.language.clone(),
            timezone: staged.hints.timezone.clone(),
            screen: staged.hints.screen,
            cores: staged.hints.cores,
            user_agent: staged.hints.user_agent.clone(),
            inferred_country: inferred,
        },
        profiles,
    }
}

fn domain_view(d: &StagedDomainSummary) -> PendingDomainView {
    PendingDomainView {
        domain: d.domain.clone(),
        cookie_count: d.cookie_count,
        http_only_count: d.http_only_count,
        secure_count: d.secure_count,
        auth_cookie_count: d.auth_cookie_count,
    }
}

impl From<SessionTransferResult> for TransferResultView {
    fn from(r: SessionTransferResult) -> Self {
        Self {
            imported_cookies: r.imported_cookies,
            aligned_fields: r.aligned_fields,
            opened_url: r.opened_url,
            warnings: r.warnings,
        }
    }
}

/// Builds a secret-free snapshot of `profile`'s effective network exit and browser
/// persona without mutating state or performing any network requests.
pub fn profile_snapshot(
    core: &Core,
    profile: &Profile,
    batch: &mut PublishBatch,
) -> TransferProfileSnapshotView {
    let status = core
        .runtime
        .status_for(profile)
        .unwrap_or(RuntimeStatus::Stopped {
            last: None,
            applied_revision: None,
            error: None,
            idle: false,
        });
    let running = matches!(status, RuntimeStatus::Running { .. });
    let saved_proxy = batch.saved_proxy(core, &profile.exit).cloned();
    let exit_kind = views::exit_kind_for(&profile.exit, saved_proxy.as_ref());
    let live_exit = if running && !matches!(profile.exit, PublicExit::None) {
        core.runtime.exit_address(&profile.id, false).ok().flatten()
    } else {
        None
    };
    let exit_country = match &live_exit {
        Some(ExitAddress::Found {
            country: Some(cc), ..
        }) => Some(cc.clone()),
        _ => saved_proxy
            .as_ref()
            .and_then(|p| p.last_check.as_ref())
            .and_then(|c| c.country.clone()),
    };
    let exit_label = match (&profile.exit, saved_proxy.as_ref()) {
        (PublicExit::Saved { .. }, Some(p)) => p
            .name
            .clone()
            .or_else(|| Some(format!("{}:{}", p.proxy.host, p.proxy.port))),
        (PublicExit::Http(p) | PublicExit::Socks5(p), _) => Some(format!("{}:{}", p.host, p.port)),
        (PublicExit::WireGuard(w), _) => Some(w.endpoint.to_string()),
        (PublicExit::Ssh(s), _) => Some(s.endpoint_label()),
        _ => None,
    };
    let booted = running
        .then(|| anclav_app::ProfileStore::state(&core.profiles, &profile.id).ok())
        .flatten();
    let browser_cap: BrowserCap = core
        .browser()
        .capability_with(profile, &status, booted.as_ref(), batch.current_image.as_ref())
        .into();

    let (os, screen, language, timezone) = resolve_browser_summary(profile, live_exit.as_ref());
    TransferProfileSnapshotView {
        id: profile.id.to_string(),
        name: profile.name.clone(),
        state: views::state(&status, None),
        location: match profile.location {
            Location::Local => "local",
            Location::Server(_) => "server",
        },
        has_browser: profile.has_browser(),
        browser_cap,
        persona_enabled: profile.persona_enabled,
        exit_kind,
        exit_country,
        exit_label,
        os,
        screen,
        language,
        timezone,
    }
}

fn resolve_browser_summary(
    profile: &Profile,
    exit: Option<&ExitAddress>,
) -> (&'static str, (u16, u16), String, String) {
    if let Some(persona) = profile.browser.as_ref() {
        let resolved = persona.resolve(&profile.device, &profile.resources, exit);
        let os = browser_os_str(persona.os());
        let screen = persona.screen();
        let language = resolved
            .config
            .get("navigator.languages")
            .and_then(|v| v.as_array())
            .and_then(|arr| arr.first())
            .and_then(|v| v.as_str())
            .map_or_else(
                || LanguageTag::of_locale(&profile.device.locale).as_str().to_owned(),
                str::to_owned,
            );
        let timezone = resolved
            .config
            .get("timezone")
            .and_then(|v| v.as_str())
            .map_or_else(|| profile.device.timezone.as_str().to_owned(), str::to_owned);
        return (os, screen, language, timezone);
    }
    let fallback_screen = SCREENS.first().copied().unwrap_or((1920, 1080));
    let language = LanguageTag::of_locale(&profile.device.locale).as_str().to_owned();
    let timezone = profile.device.timezone.as_str().to_owned();
    (
        browser_os_str(BrowserOs::Linux),
        fallback_screen,
        language,
        timezone,
    )
}

const fn browser_os_str(os: BrowserOs) -> &'static str {
    match os {
        BrowserOs::Linux => "linux",
        BrowserOs::Windows => "windows",
        BrowserOs::MacOs => "macos",
    }
}

/// Derives a clean, unique profile name from `requested` or `primary_domain`.
pub fn suggest_profile_name(
    requested: Option<&str>,
    primary_domain: Option<&str>,
    existing: &[Profile],
) -> String {
    let raw = requested
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or(primary_domain)
        .unwrap_or("Session");
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .take(PROFILE_NAME_MAX)
        .collect();
    let base = if cleaned.trim().is_empty() {
        "Session".to_owned()
    } else {
        cleaned.trim().to_owned()
    };
    let taken: HashSet<String> = existing.iter().map(|p| p.name.to_ascii_lowercase()).collect();
    if !taken.contains(&base.to_ascii_lowercase()) {
        return base;
    }
    for n in 2..=999 {
        let suffix = format!(" ({n})");
        let max_prefix = PROFILE_NAME_MAX.saturating_sub(suffix.len());
        let prefix: String = base.chars().take(max_prefix).collect();
        let candidate = format!("{}{suffix}", prefix.trim_end());
        if !taken.contains(&candidate.to_ascii_lowercase()) {
            return candidate;
        }
    }
    base
}
