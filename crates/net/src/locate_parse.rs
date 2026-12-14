//! Provider definitions and HTTP response parsers for exit location lookups.

use std::net::{IpAddr, Ipv4Addr};

use crate::Why;

/// The exit's public address, country (ISO 3166 alpha-2), optional IANA
/// timezone, and optional `(lat, lon)` coordinates in micro-degrees when the
/// service knows them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located {
    pub ip: IpAddr,
    pub country: Option<String>,
    pub timezone: Option<String>,
    pub coords: Option<(i32, i32)>,
}

impl Located {
    /// Merges optional geo metadata (`timezone`, `coords`) from a consistent observation.
    pub(crate) fn merge_meta(self, other: Self) -> Self {
        Self {
            ip: self.ip,
            country: self.country.or(other.country),
            timezone: self.timezone.or(other.timezone),
            coords: self.coords.or(other.coords),
        }
    }
}

/// Outcome of a multi-provider verified lookup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verified {
    pub located: Located,
    pub observations: Vec<Located>,
    pub cross_checked: bool,
}

/// Why a lookup found nothing: the code the app words, and what happened in
/// the log's English (the proxy's or the page's own answer), never a secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotFound {
    pub why: Why,
    pub detail: String,
}

impl From<Why> for NotFound {
    fn from(why: Why) -> Self {
        Self {
            detail: why.to_string(),
            why,
        }
    }
}

impl NotFound {
    /// True when the provider returned HTTP `429` (rate-limited) or `5xx`.
    pub fn is_transient_http(&self) -> bool {
        self.why == Why::EchoUnreadable && is_transient_http_detail(&self.detail)
    }

    /// True when this failure is a transient provider/network blip (HTTP 429/5xx,
    /// timeout, or unreachable) rather than a hard hop or TLS trust failure.
    pub fn is_transient(&self) -> bool {
        matches!(self.why, Why::TimedOut | Why::Unreachable) || self.is_transient_http()
    }
}

/// What a lookup found, or why it found nothing.
pub type Location = Result<Located, NotFound>;

/// How an address service formats its HTTP response body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EchoFormat {
    /// Cloudflare `cdn-cgi/trace` `key=value` lines (`ip=`, `loc=`).
    Trace,
    /// JSON object with `"ip"` and optional ISO-2 `"country"` string fields.
    Json,
}

/// The service asked: one small page over HTTPS on [`crate::locate::TLS_PORT`]
/// with strict TLS 1.3/1.2 certificate verification (never plaintext port 80).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Echo {
    /// Its hostname, used for DNS resolution, TLS SNI, and HTTP `Host:`.
    pub host: &'static str,
    pub path: &'static str,
    /// Optional fixed IPv4 fallback for HTTPS (`TLS_PORT`) with IP-SAN TLS
    /// verification when in-tunnel DNS is unavailable (`UNSPECIFIED` if none).
    pub addr: Ipv4Addr,
    pub format: EchoFormat,
}

/// Cloudflare's trace page: `ip=` (the address it saw) and `loc=` (that
/// address's country) among a few `key=value` lines.
pub const ECHO: Echo = Echo {
    host: "cloudflare.com",
    path: "/cdn-cgi/trace",
    addr: Ipv4Addr::new(1, 1, 1, 1),
    format: EchoFormat::Trace,
};

/// Independent HTTPS JSON fallback (`{"ip":"…","country":"…"}`).
pub const ECHO_COUNTRY_IS: Echo = Echo {
    host: "api.country.is",
    path: "/",
    addr: Ipv4Addr::UNSPECIFIED,
    format: EchoFormat::Json,
};

/// Second independent HTTPS JSON fallback (`{"ip":"…","country":"…",…}`).
pub const ECHO_IPINFO: Echo = Echo {
    host: "ipinfo.io",
    path: "/json",
    addr: Ipv4Addr::UNSPECIFIED,
    format: EchoFormat::Json,
};

/// Default provider chain for stream exits: non-Cloudflare HTTPS JSON providers
/// first (`ipinfo.io` supplies exact IANA timezone and coordinates without
/// probing Cloudflare's edge with bare TLS), with Cloudflare trace last.
pub const PROVIDERS: &[Echo] = &[ECHO_IPINFO, ECHO_COUNTRY_IS, ECHO];

/// True when `why` indicates the entry hop or exit itself cannot carry traffic,
/// so probing additional providers would waste time and must fail closed.
pub(crate) fn is_hop_failure(why: &Why) -> bool {
    matches!(
        why,
        Why::NoExit
            | Why::PacketExit
            | Why::IncompatibleEntry
            | Why::ProxyUnreachable
            | Why::ProxyTimedOut
            | Why::ProxyLoginRefused
            | Why::ProxyWantsLogin
            | Why::EntryUnreachable
            | Why::EntryTimedOut
            | Why::EntryLoginRefused
            | Why::EntryTunnelDown
            | Why::EntrySshDown
            | Why::TorBootstrapFailed
            | Why::TorBootstrapTimedOut
            | Why::TorTransportMissing
    )
}

/// The whole request. HTTP/1.1 with `Connection: close`.
pub(crate) fn request(echo: &Echo) -> Vec<u8> {
    request_for_host(echo, echo.host)
}

/// Like [`request`], using an explicit HTTP `Host:` header (e.g. fixed IP TLS fallback).
pub(crate) fn request_for_host(echo: &Echo, host: &str) -> Vec<u8> {
    let accept = match echo.format {
        EchoFormat::Trace => "text/plain",
        EchoFormat::Json => "application/json",
    };
    format!(
        "GET {} HTTP/1.1\r\nHost: {host}\r\nAccept: {accept}\r\nConnection: close\r\n\r\n",
        echo.path
    )
    .into_bytes()
}

/// True when an [`EchoUnreadable`](Why::EchoUnreadable) `detail` came from a
/// transient HTTP status (`429 Too Many Requests` or `5xx` server error).
pub(crate) fn is_transient_http_detail(detail: &str) -> bool {
    let Some(rest) = detail.strip_prefix("the page answered «") else {
        return false;
    };
    let status = rest.strip_suffix('»').unwrap_or(rest);
    let code = status
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok());
    matches!(code, Some(429 | 500..=599))
}

/// True when two independent observations agree (or are dual-stack consistent)
/// and at least one provided an ISO-2 country.
pub(crate) fn pair_settled(observations: &[Located]) -> bool {
    observations.len() == 2
        && consistent(&observations[0], &observations[1])
        && observations.iter().any(|o| o.country.is_some())
}

/// Validates an ISO 3166 alpha-2 country code (`"XX"` is unknown).
fn valid_country(code: &str) -> Option<String> {
    let trimmed = code.trim();
    if trimmed.len() == 2 && trimmed.bytes().all(|b| b.is_ascii_alphabetic()) {
        let upper = trimmed.to_ascii_uppercase();
        if upper != "XX" {
            return Some(upper);
        }
    }
    None
}

/// The address and country in a trace answer (used by unit tests).
#[cfg(test)]
pub(crate) fn answer(bytes: &[u8]) -> Location {
    answer_for(bytes, EchoFormat::Trace)
}

/// Validates a plausible IANA timezone identifier (e.g. `America/Los_Angeles` or `UTC`).
fn valid_timezone(tz: &str) -> Option<String> {
    let trimmed = tz.trim();
    let ok = !trimmed.is_empty()
        && trimmed.len() <= 64
        && (trimmed == "UTC" || trimmed.contains('/'))
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_' | b'-' | b'+'));
    ok.then(|| trimmed.to_owned())
}

#[allow(clippy::cast_possible_truncation, reason = "checked within ±180°")]
fn parse_loc_coords(loc: &str) -> Option<(i32, i32)> {
    let (lat_s, lon_s) = loc.trim().split_once(',')?;
    let (lat, lon): (f64, f64) = (lat_s.trim().parse().ok()?, lon_s.trim().parse().ok()?);
    ((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)).then(|| {
        (
            (lat * 1_000_000.0).round() as i32,
            (lon * 1_000_000.0).round() as i32,
        )
    })
}

/// Decodes an HTTP/1.1 `Transfer-Encoding: chunked` body when present.
fn decode_chunked(mut rest: &str) -> Option<String> {
    let mut out = String::new();
    loop {
        let (size_line, after) = rest.split_once("\r\n")?;
        let hex = size_line.split(';').next()?.trim();
        let len = usize::from_str_radix(hex, 16).ok()?;
        if len == 0 {
            return Some(out);
        }
        let chunk = after.get(..len)?;
        out.push_str(chunk);
        rest = after.get(len..)?.strip_prefix("\r\n")?;
    }
}

/// Parses an HTTP/1.x 200 response according to `format`.
pub(crate) fn answer_for(bytes: &[u8], format: EchoFormat) -> Location {
    let unreadable = |detail: String| NotFound {
        why: Why::EchoUnreadable,
        detail,
    };
    let text = String::from_utf8_lossy(bytes);
    let Some((head, raw_body)) = text.split_once("\r\n\r\n") else {
        return Err(unreadable(format!("not an HTTP answer ({} bytes)", bytes.len())));
    };
    let status = head.lines().next().unwrap_or_default();
    if status.split_whitespace().nth(1) != Some("200") {
        return Err(unreadable(format!("the page answered «{status}»")));
    }
    let chunked = head.lines().any(|line| {
        let Some((name, val)) = line.split_once(':') else {
            return false;
        };
        name.trim().eq_ignore_ascii_case("transfer-encoding") && val.to_ascii_lowercase().contains("chunked")
    });
    let decoded;
    let body = if chunked {
        decoded = decode_chunked(raw_body)
            .ok_or_else(|| unreadable("the page has malformed chunked encoding".into()))?;
        decoded.as_str()
    } else {
        raw_body
    };
    match format {
        EchoFormat::Trace => parse_trace(body, &unreadable),
        EchoFormat::Json => parse_json(body, &unreadable),
    }
}

fn parse_trace(body: &str, unreadable: &dyn Fn(String) -> NotFound) -> Location {
    let field = |key: &str| {
        body.lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
            .map(str::trim)
    };
    let ip = field("ip")
        .and_then(|ip| ip.parse().ok())
        .ok_or_else(|| unreadable("the page has no address".into()))?;
    let country = field("loc").and_then(valid_country);
    Ok(Located {
        ip,
        country,
        timezone: None,
        coords: None,
    })
}

fn parse_json(body: &str, unreadable: &dyn Fn(String) -> NotFound) -> Location {
    let doc: serde_json::Value =
        serde_json::from_str(body.trim()).map_err(|_| unreadable("the page is not valid JSON".into()))?;
    let field = |k: &str| doc.get(k).and_then(serde_json::Value::as_str);
    let ip = field("ip")
        .and_then(|ip| ip.trim().parse().ok())
        .ok_or_else(|| unreadable("the page has no address".into()))?;
    Ok(Located {
        ip,
        country: field("country").and_then(valid_country),
        timezone: field("timezone").and_then(valid_timezone),
        coords: field("loc").and_then(parse_loc_coords),
    })
}

/// Whether two observations agree on IP (or are dual-stack IPv4+IPv6) and have
/// non-conflicting countries.
pub(crate) fn consistent(a: &Located, b: &Located) -> bool {
    let country_ok = match (&a.country, &b.country) {
        (Some(ca), Some(cb)) => ca.eq_ignore_ascii_case(cb),
        _ => true,
    };
    country_ok && (a.ip == b.ip || a.ip.is_ipv4() != b.ip.is_ipv4())
}

/// Records a single provider probe result, queuing transient HTTP 429/5xx
/// providers for one bounded retry and preserving TLS trust failures over blips.
pub(crate) fn record_probe<'a>(
    provider: &'a Echo,
    res: Location,
    observations: &mut Vec<Located>,
    first_err: &mut Option<NotFound>,
    hop_err: &mut Option<NotFound>,
    retry: Option<&mut Vec<&'a Echo>>,
) {
    match res {
        Ok(loc) => observations.push(loc),
        Err(nf) if is_hop_failure(&nf.why) => {
            if hop_err.is_none() {
                *hop_err = Some(nf);
            }
        }
        Err(nf) => {
            if let Some(list) = retry
                && nf.is_transient_http()
            {
                list.push(provider);
            }
            if first_err.is_none() || nf.why == Why::EchoUntrusted {
                *first_err = Some(nf);
            }
        }
    }
}

pub(crate) fn build_verified(observations: Vec<Located>) -> Verified {
    let cross_checked = observations.len() >= 2;
    // Prefer an IP seen by at least two providers; otherwise the first observation.
    let chosen = observations
        .iter()
        .find(|cand| observations.iter().filter(|o| o.ip == cand.ip).count() >= 2)
        .unwrap_or(&observations[0]);
    // Prefer a country seen by at least two providers (breaks GeoIP discrepancies),
    // otherwise the chosen observation's country or a consistent fallback's.
    let majority_country = observations
        .iter()
        .filter_map(|o| o.country.as_deref())
        .find(|cc| {
            observations
                .iter()
                .filter(|o| o.country.as_deref().is_some_and(|c| c.eq_ignore_ascii_case(cc)))
                .count()
                >= 2
        });
    let country = majority_country
        .map(str::to_ascii_uppercase)
        .or_else(|| chosen.country.clone())
        .or_else(|| {
            observations
                .iter()
                .find(|o| consistent(chosen, o) && o.country.is_some())
                .and_then(|o| o.country.clone())
        });
    let mut located = Located {
        ip: chosen.ip,
        country,
        timezone: chosen.timezone.clone(),
        coords: chosen.coords,
    };
    for obs in observations.iter().filter(|o| consistent(chosen, o)) {
        located = located.merge_meta(obs.clone());
    }
    Verified {
        located,
        observations,
        cross_checked,
    }
}
