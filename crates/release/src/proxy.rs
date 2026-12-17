//! Shared host HTTP proxy resolution and TLS builder for host-side downloads
//! (guest images, Camoufox updates, AMO extensions, and harness binaries).
//!
//! Precedence:
//! 1. Explicit caller-supplied proxy (e.g. `settings.image_source.proxy`).
//! 2. `ANCLAV_HOST_PROXY` environment variable.
//! 3. Standard environment variables (`HTTPS_PROXY`, `https_proxy`,
//!    `ALL_PROXY`, `all_proxy`, `HTTP_PROXY`, `http_proxy`).
//! 4. On macOS, the system HTTPS / SOCKS / HTTP proxy (`system_proxy`), with a
//!    fail-safe direct fallback.

use std::sync::Arc;

use thiserror::Error;
use ureq::Proxy;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// Explicit host-side download proxy override environment variable.
pub const HOST_PROXY_ENV: &str = "ANCLAV_HOST_PROXY";

/// Standard proxy environment variables consulted after [`HOST_PROXY_ENV`].
const STANDARD_PROXY_ENVS: [&str; 6] = [
    "HTTPS_PROXY",
    "https_proxy",
    "ALL_PROXY",
    "all_proxy",
    "HTTP_PROXY",
    "http_proxy",
];

/// Proxy URL schemes permitted for host-side downloads.
const ALLOWED_SCHEMES: [&str; 5] = ["http", "https", "socks4", "socks5", "socks5h"];

/// Typed host proxy configuration errors. Messages are strictly static so
/// embedded proxy credentials (`user:pass@`) can never leak into logs or errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ProxyConfigError {
    #[error("unsupported host proxy scheme (allowed: http, https, socks4, socks5, socks5h)")]
    UnsupportedScheme,
    #[error("malformed host proxy URL")]
    Malformed,
}

/// Validates and parses a host proxy URL without ever echoing credentials on error.
pub fn parse_proxy_url(raw: &str) -> Result<Proxy, ProxyConfigError> {
    let normalized = normalize_proxy_url(raw)?;
    Proxy::new(&normalized).map_err(|_| ProxyConfigError::Malformed)
}

/// Resolves the host proxy for an outbound host download.
///
/// When `allow_ambient` is `false` (used only for loopback test servers),
/// ambient environment variables and macOS system proxies are ignored unless
/// `explicit` is provided.
pub(crate) fn resolve_host_proxy(
    explicit: Option<&str>,
    allow_ambient: bool,
) -> Result<Option<Proxy>, ProxyConfigError> {
    let url = if allow_ambient {
        resolve_proxy_url_with(explicit, |key| std::env::var(key).ok(), read_system_proxy)?
    } else {
        resolve_proxy_url_with(explicit, |_| None, || None)?
    };
    url.map(|u| Proxy::new(&u).map_err(|_| ProxyConfigError::Malformed))
        .transpose()
}

/// Pure proxy URL resolver with injectable env/system lookup for deterministic tests.
pub(crate) fn resolve_proxy_url_with(
    explicit: Option<&str>,
    env: impl Fn(&str) -> Option<String>,
    system: impl FnOnce() -> Option<String>,
) -> Result<Option<String>, ProxyConfigError> {
    if let Some(raw) = non_empty(explicit) {
        return normalize_proxy_url(raw).map(Some);
    }
    if let Some(raw) = env(HOST_PROXY_ENV)
        && let Some(trimmed) = non_empty(Some(&raw))
    {
        return normalize_proxy_url(trimmed).map(Some);
    }
    for var in STANDARD_PROXY_ENVS {
        if let Some(raw) = env(var)
            && let Some(trimmed) = non_empty(Some(&raw))
        {
            return normalize_proxy_url(trimmed).map(Some);
        }
    }
    // System proxy lookup is fail-safe: an unexpected OS value falls back to direct.
    if let Some(raw) = system()
        && let Some(trimmed) = non_empty(Some(&raw))
        && let Ok(valid) = normalize_proxy_url(trimmed)
    {
        return Ok(Some(valid));
    }
    Ok(None)
}

/// Shared rustls + Mozilla `WebPki` root configuration used by all host downloaders.
pub(crate) fn host_tls_config() -> TlsConfig {
    TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(RootCerts::WebPki)
        .unversioned_rustls_crypto_provider(ring_provider())
        .build()
}

/// The ring the exits' TLS already brings. rustls marks it old for its lack of
/// post-quantum key exchange, which signed, public files do not need; aws-lc-rs
/// would add a C library of megabytes (as in `anclav-net`).
#[allow(deprecated, reason = "ring on purpose across host downloaders")]
fn ring_provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

fn non_empty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|s| !s.is_empty())
}

fn normalize_proxy_url(raw: &str) -> Result<String, ProxyConfigError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed
            .bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
    {
        return Err(ProxyConfigError::Malformed);
    }
    let Some((scheme_raw, rest)) = trimmed.split_once("://") else {
        return Err(ProxyConfigError::Malformed);
    };
    let scheme = scheme_raw.to_ascii_lowercase();
    if !ALLOWED_SCHEMES.contains(&scheme.as_str()) {
        return Err(ProxyConfigError::UnsupportedScheme);
    }
    if rest.contains('?') || rest.contains('#') {
        return Err(ProxyConfigError::Malformed);
    }
    let (authority, path) = match rest.split_once('/') {
        Some((auth, tail)) => (auth, tail),
        None => (rest, ""),
    };
    if !path.is_empty() {
        return Err(ProxyConfigError::Malformed);
    }
    let host_port = match authority.rsplit_once('@') {
        Some((userinfo, hp)) if !userinfo.is_empty() => hp,
        Some(_) => return Err(ProxyConfigError::Malformed),
        None => authority,
    };
    validate_host_port(host_port)?;
    let normalized = format!("{scheme}://{authority}");
    // Verify ureq accepts the normalized form before returning it.
    let _ = Proxy::new(&normalized).map_err(|_| ProxyConfigError::Malformed)?;
    Ok(normalized)
}

fn validate_host_port(host_port: &str) -> Result<(), ProxyConfigError> {
    if host_port.is_empty() {
        return Err(ProxyConfigError::Malformed);
    }
    let (host, port) = if let Some(after_open) = host_port.strip_prefix('[') {
        let Some((ip, tail)) = after_open.split_once(']') else {
            return Err(ProxyConfigError::Malformed);
        };
        if ip.is_empty() || ip.parse::<std::net::Ipv6Addr>().is_err() {
            return Err(ProxyConfigError::Malformed);
        }
        let port = match tail {
            "" => None,
            t => Some(t.strip_prefix(':').ok_or(ProxyConfigError::Malformed)?),
        };
        (ip, port)
    } else if let Some((h, p)) = host_port.rsplit_once(':') {
        if h.contains(':') {
            return Err(ProxyConfigError::Malformed);
        }
        (h, Some(p))
    } else {
        (host_port, None)
    };
    if host.is_empty() || host.bytes().any(|b| b == b'/' || b == b'@') {
        return Err(ProxyConfigError::Malformed);
    }
    if let Some(p) = port {
        let parsed: u16 = p.parse().map_err(|_| ProxyConfigError::Malformed)?;
        if parsed == 0 {
            return Err(ProxyConfigError::Malformed);
        }
    }
    Ok(())
}

fn read_system_proxy() -> Option<String> {
    crate::system_proxy::read().url
}

#[cfg(test)]
#[path = "proxy_tests.rs"]
mod tests;
