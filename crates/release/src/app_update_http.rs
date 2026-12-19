//! Allowlisted GETs for the desktop update: every redirect hop checked against
//! the strict host allowlist before it is followed, through the host's proxy and
//! TLS, with bounded bodies and deadlines. Binary/archive downloads strictly pin
//! to GitHub release hosts; only small signed metadata fetches permit the
//! `anclav.sh` passive proxy.

use std::io::Read as _;
use std::time::{Duration, Instant};

use ureq::Agent;

use crate::error::ReleaseError;
use crate::proxy::{host_tls_config, resolve_host_proxy};

const MAX_REDIRECTS: u32 = 6;
const METADATA_TIMEOUT: Duration = Duration::from_secs(10);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const READ_TIMEOUT: Duration = Duration::from_secs(30);
const USER_AGENT: &str = "anclav";

const ALLOWED_DOWNLOAD_HOSTS: [&str; 3] = [
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

const ALLOWED_METADATA_HOSTS: [&str; 4] = [
    "anclav.sh",
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

fn is_bad_url_chars(s: &str) -> bool {
    s.is_empty()
        || s.bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace() || b == b'\\')
}

pub(crate) fn parse_clean_uri(raw: &str) -> Result<ureq::http::Uri, ReleaseError> {
    let url = raw.trim();
    if is_bad_url_chars(url) {
        return Err(ReleaseError::Malformed("url".into()));
    }
    let uri: ureq::http::Uri = url.parse().map_err(|_| ReleaseError::Malformed("url".into()))?;
    if uri.authority().is_some_and(|a| a.as_str().contains('@')) {
        return Err(ReleaseError::Malformed("url".into()));
    }
    Ok(uri)
}

pub(crate) fn fetch_metadata_small(
    url: &str,
    limit: u64,
    allow_loopback: bool,
) -> Result<Vec<u8>, ReleaseError> {
    let mut resp = get_with_hosts(
        url,
        &ALLOWED_METADATA_HOSTS,
        allow_loopback,
        Some(Instant::now() + METADATA_TIMEOUT),
    )?;
    let mut body = Vec::new();
    resp.body_mut()
        .as_reader()
        .take(limit + 1)
        .read_to_end(&mut body)?;
    if body.len() as u64 > limit {
        return Err(ReleaseError::Malformed("response too large".into()));
    }
    Ok(body)
}

pub(crate) fn get_allowlisted(
    initial_url: &str,
    allow_loopback: bool,
    deadline: Option<Instant>,
) -> Result<ureq::http::Response<ureq::Body>, ReleaseError> {
    get_with_hosts(initial_url, &ALLOWED_DOWNLOAD_HOSTS, allow_loopback, deadline)
}

fn get_with_hosts(
    initial_url: &str,
    allowed_hosts: &[&str],
    allow_loopback: bool,
    deadline: Option<Instant>,
) -> Result<ureq::http::Response<ureq::Body>, ReleaseError> {
    let mut current = validate_hop_url_with(initial_url, allowed_hosts, allow_loopback)?;
    for hops in 0..=MAX_REDIRECTS {
        let agent = build_agent(current.1, deadline)?;
        let resp = match agent.get(&current.0).header("User-Agent", USER_AGENT).call() {
            Ok(r) => r,
            Err(ureq::Error::StatusCode(404)) => return Err(ReleaseError::NotPublished(current.0)),
            Err(e) => return Err(e.into()),
        };
        if resp.status().is_redirection() {
            if hops == MAX_REDIRECTS {
                return Err(ReleaseError::Malformed("too many redirects".into()));
            }
            let loc = resp
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| ReleaseError::Malformed("missing redirect location".into()))?;
            current =
                validate_hop_url_with(&resolve_redirect(&current.0, loc)?, allowed_hosts, allow_loopback)?;
            continue;
        }
        if resp.status().as_u16() != 200 {
            return Err(ReleaseError::Network(format!(
                "unexpected status {}",
                resp.status().as_u16()
            )));
        }
        return Ok(resp);
    }
    Err(ReleaseError::Malformed("too many redirects".into()))
}

fn validate_hop_url_with(
    raw: &str,
    allowed_hosts: &[&str],
    allow_loopback: bool,
) -> Result<(String, bool), ReleaseError> {
    let url = raw.trim();
    let uri = parse_clean_uri(url)?;
    let host = uri
        .host()
        .filter(|h| !h.is_empty())
        .ok_or_else(|| ReleaseError::Malformed("url".into()))?;
    match uri.scheme_str() {
        Some("https") if allowed_hosts.iter().any(|h| host.eq_ignore_ascii_case(h)) => {
            Ok((url.to_owned(), true))
        }
        #[cfg(test)]
        Some("http") if allow_loopback && is_loopback_host(host) => Ok((url.to_owned(), false)),
        _ => {
            let _ = allow_loopback;
            Err(ReleaseError::Malformed(format!("disallowed host {host:?}")))
        }
    }
}

fn resolve_redirect(base: &str, location: &str) -> Result<String, ReleaseError> {
    let loc = location.trim();
    if is_bad_url_chars(loc) || loc.starts_with("//") {
        return Err(ReleaseError::Malformed("redirect".into()));
    }
    if loc.starts_with("https://") || loc.starts_with("http://") {
        return Ok(loc.to_owned());
    }
    if loc.starts_with('/') {
        let uri: ureq::http::Uri = base.parse().map_err(|_| ReleaseError::Malformed("base".into()))?;
        let (Some(scheme), Some(auth)) = (uri.scheme_str(), uri.authority()) else {
            return Err(ReleaseError::Malformed("base".into()));
        };
        return Ok(format!("{scheme}://{auth}{loc}"));
    }
    Err(ReleaseError::Malformed("redirect".into()))
}

fn build_agent(https_only: bool, deadline: Option<Instant>) -> Result<Agent, ReleaseError> {
    let proxy =
        resolve_host_proxy(None, https_only).map_err(|e| ReleaseError::Malformed(format!("proxy: {e}")))?;
    let mut b = Agent::config_builder()
        .tls_config(host_tls_config())
        .proxy(proxy)
        .https_only(https_only)
        .max_redirects(0);
    if let Some(end) = deadline {
        let rem = end.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            return Err(ReleaseError::Network("timed out".into()));
        }
        b = b.timeout_connect(Some(rem)).timeout_global(Some(rem));
    } else {
        b = b
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_per_read(Some(READ_TIMEOUT));
    }
    Ok(b.build().new_agent())
}

#[cfg(test)]
pub(crate) fn is_loopback_host(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host
            .trim_matches(['[', ']'])
            .parse::<std::net::IpAddr>()
            .is_ok_and(|a| a.is_loopback())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_and_download_host_allowlists_pin_anclav_sh_to_metadata_only() {
        assert!(
            validate_hop_url_with(
                "https://anclav.sh/updates/macos/aarch64/app-update.json",
                &ALLOWED_METADATA_HOSTS,
                false,
            )
            .is_ok()
        );
        assert!(
            validate_hop_url_with(
                "https://anclav.sh/updates/macos/aarch64/app-update.json.sig",
                &ALLOWED_METADATA_HOSTS,
                false,
            )
            .is_ok()
        );
        assert!(
            validate_hop_url_with(
                "https://github.com/anclav-dev/anclav/releases/latest/download/app-update.json",
                &ALLOWED_METADATA_HOSTS,
                false,
            )
            .is_ok()
        );

        // Binary downloads MUST strictly reject anclav.sh.
        assert!(
            validate_hop_url_with(
                "https://anclav.sh/updates/macos/aarch64/anclav.app.tar.gz",
                &ALLOWED_DOWNLOAD_HOSTS,
                false,
            )
            .is_err()
        );
        assert!(
            validate_hop_url_with(
                "https://github.com/anclav-dev/anclav/releases/download/v0.3.9/anclav.app.tar.gz",
                &ALLOWED_DOWNLOAD_HOSTS,
                false,
            )
            .is_ok()
        );
        assert!(
            validate_hop_url_with(
                "https://release-assets.githubusercontent.com/github-production-release-asset/123",
                &ALLOWED_DOWNLOAD_HOSTS,
                false,
            )
            .is_ok()
        );

        // Disallowed third-party hosts and non-HTTPS URLs are rejected for both.
        for bad in [
            "https://evil.example/app-update.json",
            "https://sub.anclav.sh/updates/macos/aarch64/app-update.json",
            "http://anclav.sh/updates/macos/aarch64/app-update.json",
            "https://anclav.sh@evil.example/updates/macos/aarch64/app-update.json",
        ] {
            assert!(
                validate_hop_url_with(bad, &ALLOWED_METADATA_HOSTS, false).is_err(),
                "metadata must reject {bad}"
            );
            assert!(
                validate_hop_url_with(bad, &ALLOWED_DOWNLOAD_HOSTS, false).is_err(),
                "download must reject {bad}"
            );
        }
    }
}
