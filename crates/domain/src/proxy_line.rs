//! One pasted line that names a proxy, as proxy providers hand it out: the type, host,
//! port, user and password are read out of it. Pure text work; the password is a
//! secret, so nothing here prints it or puts it in an error.

use std::collections::HashSet;
use std::fmt;
use std::net::IpAddr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::network::percent_decode;
use crate::proxy::{check_credential, check_host};
use crate::proxy_library::ProxyKey;

/// Maximum number of non-empty, non-comment lines processed in one bulk import.
pub const BULK_MAX_LINES: usize = 200;

/// The kinds of proxy exit a line can name.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyKind {
    Http,
    #[default]
    Socks5,
}

/// What a line says. `kind` is `None` when the line has no scheme: the caller keeps
/// the type that was chosen before. `password` is `None` when the line names a user
/// only.
#[derive(Clone, PartialEq, Eq)]
pub struct ParsedProxy {
    pub kind: Option<ProxyKind>,
    /// Lower case, without the brackets of an IPv6 address.
    pub host: String,
    pub port: u16,
    pub user: Option<String>,
    pub password: Option<String>,
}

/// Why a line is not a proxy. Never carries the line or a part of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ProxyLineError {
    #[error("the line is empty")]
    Empty,
    #[error("paste one line: the text has several")]
    SeveralLines,
    #[error("the scheme is not one of http, socks5, socks5h or socks")]
    Scheme,
    #[error("https:// proxies (CONNECT over TLS) are not supported: use http:// or socks5://")]
    Https,
    #[error("the line is not host:port, user:password@host:port or host:port:user:password")]
    Shape,
    #[error("the line has no port: add it as host:port")]
    PortMissing,
    #[error("encode #, /, ? and % in proxy credentials as %23, %2F, %3F and %25")]
    Escape,
    #[error("proxy host must be a host name or an IP address")]
    Host,
    #[error("proxy port must be 1–65535")]
    Port,
    #[error("proxy user and password must be 1–255 bytes without control characters")]
    Credentials,
    #[error("the proxy line has a user but no password")]
    PasswordMissing,
}

impl ParsedProxy {
    /// `host:port`, with an IPv6 address in brackets: what the address field holds.
    pub fn endpoint(&self) -> String {
        if self.host.contains(':') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }
}

impl fmt::Debug for ParsedProxy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ParsedProxy")
            .field("kind", &self.kind)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("user", &self.user)
            .field("password", &self.password.as_ref().map(|_| "***"))
            .finish()
    }
}

/// The reader of proxy lines.
#[derive(Debug)]
pub struct ProxyLine;

/// One parsed proxy from a bulk list, with its resolved kind and 1-based line number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkEntry {
    pub line_number: usize,
    pub kind: ProxyKind,
    pub parsed: ParsedProxy,
}

impl BulkEntry {
    pub fn key(&self) -> ProxyKey {
        ProxyKey::new(
            self.kind,
            &self.parsed.host,
            self.parsed.port,
            self.parsed.user.as_deref(),
        )
    }
}

/// One invalid line from a bulk list. Never contains the input line or password.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkInvalid {
    pub line_number: usize,
    pub error: ProxyLineError,
}

/// Outcome of parsing a multi-line proxy list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BulkParseResult {
    pub entries: Vec<BulkEntry>,
    pub duplicates: usize,
    pub invalid: Vec<BulkInvalid>,
    pub truncated: usize,
}

impl ProxyLine {
    pub fn parse(line: &str) -> Result<ParsedProxy, ProxyLineError> {
        let line = line.trim();
        if line.is_empty() {
            return Err(ProxyLineError::Empty);
        }
        if line.contains(['\n', '\r']) {
            return Err(ProxyLineError::SeveralLines);
        }
        let (kind, rest) = match line.split_once("://") {
            Some((scheme, rest)) => (Some(kind_of(scheme)?), cut_path(rest)?),
            None => (None, line),
        };
        let found = if rest.contains('@') {
            if kind.is_some() {
                let (auth, address) = rest.rsplit_once('@').ok_or(ProxyLineError::Shape)?;
                let (host, port) = host_port(address)?;
                let (user, password) = login(auth)?;
                Found {
                    host,
                    port,
                    user: Some(user),
                    password,
                }
            } else {
                with_at(rest)?
            }
        } else {
            with_colons(rest)?
        };
        found.finish(kind)
    }

    /// Parses a multi-line proxy list: skips blank lines and `#` comments, caps at
    /// [`BULK_MAX_LINES`] active lines, deduplicates by [`ProxyKey`], and never puts
    /// passwords or raw lines into error entries.
    pub fn parse_many(text: &str, default_kind: ProxyKind) -> BulkParseResult {
        let mut result = BulkParseResult::default();
        let mut seen = HashSet::new();
        let mut processed = 0usize;
        for (idx, raw) in text.lines().enumerate() {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if processed >= BULK_MAX_LINES {
                result.truncated += 1;
                continue;
            }
            processed += 1;
            let line_number = idx + 1;
            match Self::parse(trimmed) {
                Ok(parsed) if parsed.user.is_some() && parsed.password.is_none() => {
                    result.invalid.push(BulkInvalid {
                        line_number,
                        error: ProxyLineError::PasswordMissing,
                    });
                }
                Ok(parsed) => {
                    let kind = parsed.kind.unwrap_or(default_kind);
                    let entry = BulkEntry {
                        line_number,
                        kind,
                        parsed,
                    };
                    if seen.insert(entry.key()) {
                        result.entries.push(entry);
                    } else {
                        result.duplicates += 1;
                    }
                }
                Err(error) => result.invalid.push(BulkInvalid { line_number, error }),
            }
        }
        result
    }
}

fn kind_of(scheme: &str) -> Result<ProxyKind, ProxyLineError> {
    match scheme.to_ascii_lowercase().as_str() {
        "http" => Ok(ProxyKind::Http),
        // curl's socks5h means "names go to the proxy", which is all we ever do.
        "socks5" | "socks5h" | "socks" => Ok(ProxyKind::Socks5),
        "https" => Err(ProxyLineError::Https),
        _ => Err(ProxyLineError::Scheme),
    }
}

/// A URL's path, query and fragment say nothing about the proxy.
fn cut_path(rest: &str) -> Result<&str, ProxyLineError> {
    let Some((authority, tail)) = rest.split_once(['/', '?', '#']) else {
        return Ok(rest);
    };
    // A delimiter in unescaped userinfo could turn a password into a port.
    if tail.contains('@') {
        return Err(ProxyLineError::Escape);
    }
    Ok(authority)
}

/// The parts of a line before they are checked.
struct Found<'a> {
    host: &'a str,
    port: u16,
    user: Option<String>,
    password: Option<String>,
}

impl Found<'_> {
    fn finish(self, kind: Option<ProxyKind>) -> Result<ParsedProxy, ProxyLineError> {
        let host = self.host.to_ascii_lowercase();
        check_host(&host).map_err(|_| ProxyLineError::Host)?;
        for secret in [&self.user, &self.password].into_iter().flatten() {
            check_credential(secret).map_err(|_| ProxyLineError::Credentials)?;
        }
        Ok(ParsedProxy {
            kind,
            host,
            port: self.port,
            user: self.user,
            password: self.password,
        })
    }
}

/// `host:port` with the host of an IPv6 address in brackets.
fn host_port(text: &str) -> Result<(&str, u16), ProxyLineError> {
    let (host, port) = if let Some(v6) = text.strip_prefix('[') {
        let (host, after) = v6.split_once(']').ok_or(ProxyLineError::Shape)?;
        match after.strip_prefix(':') {
            Some(port) => (host, port),
            None if after.is_empty() => return Err(ProxyLineError::PortMissing),
            None => return Err(ProxyLineError::Shape),
        }
    } else {
        match text.split_once(':') {
            Some((host, port)) if !port.contains(':') => (host, port),
            Some(_) => return Err(ProxyLineError::Shape),
            None => return Err(ProxyLineError::PortMissing),
        }
    };
    Ok((host, port_of(port)?))
}

fn port_of(port: &str) -> Result<u16, ProxyLineError> {
    if port.is_empty() {
        return Err(ProxyLineError::PortMissing);
    }
    if !port.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ProxyLineError::Shape);
    }
    // Digits that are no port (99999, 0) are a wrong port, not a wrong shape.
    match port.parse::<u64>().ok().and_then(|n| u16::try_from(n).ok()) {
        Some(n) if n > 0 => Ok(n),
        _ => Err(ProxyLineError::Port),
    }
}

/// `user[:password]`, each part percent-encoded.
fn login(text: &str) -> Result<(String, Option<String>), ProxyLineError> {
    let decode = |s: &str| percent_decode(s).map_err(|_| ProxyLineError::Escape);
    match text.split_once(':') {
        Some((user, password)) => Ok((decode(user)?, Some(decode(password)?))),
        None => Ok((decode(text)?, None)),
    }
}

/// How much a host looks like a host and not like a user name: an IP address, then
/// a dotted name, then anything else.
fn hostness(host: &str) -> u8 {
    if host.parse::<IpAddr>().is_ok() {
        2
    } else {
        u8::from(host.contains('.'))
    }
}

/// An address read from one side of an `@`, with the login on the other side.
type Side<'a> = ((&'a str, u16), &'a str);

fn side<'a>(address: &'a str, login: &'a str) -> Result<Side<'a>, ProxyLineError> {
    Ok((host_port(address)?, login))
}

/// `user:password@host:port` or `host:port@user:password`. Both are tried; when both
/// fit, the side that looks more like a host is the host.
fn with_at(text: &str) -> Result<Found<'_>, ProxyLineError> {
    // The address of the usual form follows the last @ (a password may hold one);
    // the address of the other comes first.
    let usual = text
        .rsplit_once('@')
        .map(|(login, address)| side(address.strip_suffix('/').unwrap_or(address), login));
    let reversed = text.split_once('@').map(|(address, login)| side(address, login));
    let (Some(usual), Some(reversed)) = (usual, reversed) else {
        return Err(ProxyLineError::Shape);
    };
    let ((host, port), login_part) = match (usual, reversed) {
        (Ok(u), Ok(r)) if hostness(r.0.0) > hostness(u.0.0) => r,
        (Ok(found), _) | (Err(_), Ok(found)) => found,
        // The more telling of the two failures: a wrong shape says little.
        (Err(u), Err(r)) => return Err(if u == ProxyLineError::Shape { r } else { u }),
    };
    let (user, password) = login(login_part)?;
    Ok(Found {
        host,
        port,
        user: Some(user),
        password,
    })
}

/// `host:port` or `host:port:user:password` (the password may hold colons).
fn with_colons(text: &str) -> Result<Found<'_>, ProxyLineError> {
    let (host, rest) = match text.strip_prefix('[') {
        Some(v6) => {
            let (host, after) = v6.split_once(']').ok_or(ProxyLineError::Shape)?;
            (host, after.strip_prefix(':').ok_or(ProxyLineError::PortMissing)?)
        }
        None => text.split_once(':').ok_or(ProxyLineError::PortMissing)?,
    };
    let Some((port, login_part)) = rest.split_once(':') else {
        return Ok(Found {
            host,
            port: port_of(rest.strip_suffix('/').unwrap_or(rest))?,
            user: None,
            password: None,
        });
    };
    let (user, password) = login_part.split_once(':').ok_or(ProxyLineError::Shape)?;
    Ok(Found {
        host,
        port: port_of(port)?,
        user: Some(user.to_owned()),
        password: Some(password.to_owned()),
    })
}

#[cfg(test)]
#[path = "proxy_line_tests.rs"]
mod tests;
