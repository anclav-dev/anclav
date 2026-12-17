//! The system's own proxy settings on macOS, read with `scutil --proxy`
//! (read-only, bounded, cached briefly): the proxy it names for HTTPS, SOCKS or
//! HTTP, and whether it sets proxies by an automatic configuration (a PAC file or
//! WPAD), which the app does not run but names when going straight out fails.

#[cfg(target_os = "macos")]
use std::sync::Mutex;
#[cfg(any(target_os = "macos", all(unix, test)))]
use std::time::Duration;
#[cfg(target_os = "macos")]
use std::time::Instant;

#[cfg(target_os = "macos")]
const SCUTIL_PATH: &str = "/usr/sbin/scutil";
#[cfg(target_os = "macos")]
const SCUTIL_TIMEOUT: Duration = Duration::from_secs(2);
#[cfg(any(target_os = "macos", all(unix, test)))]
const SCUTIL_MAX_OUTPUT_BYTES: u64 = 256 * 1024;
#[cfg(target_os = "macos")]
const SYSTEM_PROXY_CACHE_TTL: Duration = Duration::from_secs(30);

/// What the system's proxy settings say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SystemProxy {
    /// The proxy named for HTTPS, SOCKS or HTTP, as a URL.
    pub url: Option<String>,
    /// Proxies are set by a PAC file or WPAD.
    pub automatic: bool,
}

/// Parses `scutil --proxy` output: the proxy URL (`HTTPS` > `SOCKS` > `HTTP`) and
/// whether a PAC file or WPAD sets proxies.
///
/// Only top-level dictionary entries are inspected; nested blocks such as
/// `ExceptionsList : <array> { ... }` are skipped.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn parse(output: &str) -> SystemProxy {
    SystemProxy {
        url: parse_url(output),
        automatic: top_level(output).any(|(key, val)| {
            matches!(key, "ProxyAutoConfigEnable" | "ProxyAutoDiscoveryEnable") && val == "1"
        }),
    }
}

/// The top-level `key : value` lines of `scutil` output.
#[cfg(any(target_os = "macos", test))]
fn top_level(output: &str) -> impl Iterator<Item = (&str, &str)> {
    let mut depth: usize = 0;
    output.lines().filter_map(move |raw_line| {
        let line = raw_line.trim();
        let opens = line.bytes().filter(|&b| b == b'{').count();
        let closes = line.bytes().filter(|&b| b == b'}').count();
        let entry = (depth == 1 && opens == 0 && closes == 0)
            .then(|| line.split_once(':'))
            .flatten()
            .map(|(k, v)| (k.trim(), v.trim()));
        depth = depth.saturating_add(opens).saturating_sub(closes);
        entry
    })
}

#[cfg(any(target_os = "macos", test))]
fn parse_url(output: &str) -> Option<String> {
    #[derive(Default)]
    struct ScutilEntry<'a> {
        enabled: bool,
        host: Option<&'a str>,
        port: Option<u16>,
    }

    let mut plain = ScutilEntry::default();
    let mut secure = ScutilEntry::default();
    let mut socks = ScutilEntry::default();

    for (key, val) in top_level(output) {
        match key {
            "HTTPSEnable" => secure.enabled = val == "1",
            "HTTPSProxy" => secure.host = valid_scutil_host(val),
            "HTTPSPort" => secure.port = parse_nonzero_port(val),
            "SOCKSEnable" => socks.enabled = val == "1",
            "SOCKSProxy" => socks.host = valid_scutil_host(val),
            "SOCKSPort" => socks.port = parse_nonzero_port(val),
            "HTTPEnable" => plain.enabled = val == "1",
            "HTTPProxy" => plain.host = valid_scutil_host(val),
            "HTTPPort" => plain.port = parse_nonzero_port(val),
            _ => {}
        }
    }

    if secure.enabled
        && let (Some(host), Some(port)) = (secure.host, secure.port)
    {
        return Some(format_proxy_endpoint("http", host, port));
    }
    if socks.enabled
        && let (Some(host), Some(port)) = (socks.host, socks.port)
    {
        return Some(format_proxy_endpoint("socks5h", host, port));
    }
    if plain.enabled
        && let (Some(host), Some(port)) = (plain.host, plain.port)
    {
        return Some(format_proxy_endpoint("http", host, port));
    }
    None
}

#[cfg(any(target_os = "macos", test))]
fn valid_scutil_host(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed
            .bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace() || b == b'/' || b == b'@')
    {
        return None;
    }
    Some(trimmed)
}

#[cfg(any(target_os = "macos", test))]
fn parse_nonzero_port(raw: &str) -> Option<u16> {
    raw.trim().parse::<u16>().ok().filter(|&p| p > 0)
}

#[cfg(any(target_os = "macos", test))]
fn format_proxy_endpoint(scheme: &str, host: &str, port: u16) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("{scheme}://[{host}]:{port}")
    } else {
        format!("{scheme}://{host}:{port}")
    }
}

/// What the system's settings say now (cached for a short while).
#[cfg(target_os = "macos")]
pub(crate) fn read() -> SystemProxy {
    static CACHE: Mutex<Option<(Instant, SystemProxy)>> = Mutex::new(None);
    let now = Instant::now();
    if let Ok(guard) = CACHE.lock()
        && let Some((captured, cached)) = guard.as_ref()
        && now.saturating_duration_since(*captured) < SYSTEM_PROXY_CACHE_TTL
    {
        return cached.clone();
    }
    let fresh = run_bounded_stdout(SCUTIL_PATH, &["--proxy"], SCUTIL_TIMEOUT, SCUTIL_MAX_OUTPUT_BYTES)
        .map(|text| parse(&text))
        .unwrap_or_default();
    if let Ok(mut guard) = CACHE.lock() {
        *guard = Some((Instant::now(), fresh.clone()));
    }
    fresh
}

/// Elsewhere the app reads no system settings.
#[cfg(not(target_os = "macos"))]
pub(crate) fn read() -> SystemProxy {
    SystemProxy::default()
}

/// Whether this computer sets proxies by a PAC file or WPAD.
pub(crate) fn automatic() -> bool {
    read().automatic
}

/// Runs `program` with `args`, draining stdout concurrently so outputs larger
/// than the 64 KiB OS pipe buffer (e.g. a large `scutil` `ExceptionsList`)
/// cannot stall the child before `wait`. Retains at most `max_bytes`.
#[cfg(any(target_os = "macos", all(unix, test)))]
pub(crate) fn run_bounded_stdout(
    program: &str,
    args: &[&str],
    timeout: Duration,
    max_bytes: u64,
) -> Option<String> {
    use std::process::Command;

    let cap = usize::try_from(max_bytes).unwrap_or(usize::MAX);
    let mut cmd = Command::new(program);
    cmd.args(args);
    let out =
        anclav_host_program::run_bounded(&mut cmd, anclav_host_program::RunLimits::new(timeout, cap, 0))
            .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8(out.stdout).ok()
}

#[cfg(test)]
#[path = "system_proxy_tests.rs"]
mod tests;
