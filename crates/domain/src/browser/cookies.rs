//! Cookies going into and out of the profile's browser (ADR 0013): read from a
//! file the person picked (a browser extension's JSON export or a Netscape
//! `cookies.txt`), each one checked, the unreadable ones counted and left out;
//! written back in either form. A cookie is a sign-in: it is never shown in a
//! log or an error, only counted.

use std::fmt::{self, Write as _};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;

/// More than a browser keeps (Firefox: 3000 by default).
pub const COOKIES_MAX: usize = 20_000;
/// The largest cookie file read.
pub const COOKIE_BYTES_MAX: usize = 8 << 20;
/// A cookie's value: browsers keep 4096 bytes of name and value.
const VALUE_MAX: usize = 4096;
const HOST_MAX: usize = 255;
const PATH_MAX: usize = 1024;
/// The last second of year 9999: no later expiry is real.
const EXPIRY_MAX: i64 = 253_402_300_799;
#[allow(clippy::cast_precision_loss, reason = "exact: below 2^53")]
const EXPIRY_MAX_F64: f64 = EXPIRY_MAX as f64;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum CookieFileError {
    #[error("the cookie file is larger than {} MiB", COOKIE_BYTES_MAX >> 20)]
    TooLarge,
    #[error("the file has more than {COOKIES_MAX} cookies")]
    TooMany,
    #[error("the file holds no cookie that can be read (JSON or Netscape cookies.txt)")]
    NotCookies,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SameSite {
    None,
    Lax,
    Strict,
    /// The site set none: the browser's default applies.
    Unset,
}

/// One cookie, checked: a host (with a leading dot when it is for the
/// subdomains too), a path from `/`, a name and value without control
/// characters, an expiry in seconds since 1970 or none (a session's).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawCookie", into = "RawCookie")]
pub struct Cookie {
    host: String,
    path: String,
    name: String,
    value: String,
    expiry: Option<i64>,
    secure: bool,
    http_only: bool,
    same_site: SameSite,
}

#[derive(Serialize, Deserialize)]
struct RawCookie {
    host: String,
    path: String,
    name: String,
    value: String,
    expiry: Option<i64>,
    secure: bool,
    http_only: bool,
    same_site: SameSite,
}

impl fmt::Debug for Cookie {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Cookie(***)")
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error("not a cookie a browser keeps")]
pub struct CookieError;

impl TryFrom<RawCookie> for Cookie {
    type Error = CookieError;
    fn try_from(r: RawCookie) -> Result<Self, CookieError> {
        let plain = |s: &str| !s.chars().any(|c| c.is_control() || c == ';');
        let bare = r.host.strip_prefix('.').unwrap_or(&r.host);
        let host_ok = !bare.is_empty()
            && r.host.len() <= HOST_MAX
            && bare
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b':' | b'[' | b']'));
        let path_ok = r.path.starts_with('/') && r.path.len() <= PATH_MAX && plain(&r.path);
        let name_ok = !r.name.contains('=') && plain(&r.name);
        let value_ok = r.name.len() + r.value.len() <= VALUE_MAX && plain(&r.value);
        let expiry_ok = r.expiry.is_none_or(|e| (0..=EXPIRY_MAX).contains(&e));
        if host_ok
            && path_ok
            && name_ok
            && value_ok
            && expiry_ok
            && !(r.name.is_empty() && r.value.is_empty())
        {
            Ok(Self {
                host: r.host.to_ascii_lowercase(),
                path: r.path,
                name: r.name,
                value: r.value,
                expiry: r.expiry,
                secure: r.secure,
                http_only: r.http_only,
                same_site: r.same_site,
            })
        } else {
            Err(CookieError)
        }
    }
}

impl From<Cookie> for RawCookie {
    fn from(c: Cookie) -> Self {
        Self {
            host: c.host,
            path: c.path,
            name: c.name,
            value: c.value,
            expiry: c.expiry,
            secure: c.secure,
            http_only: c.http_only,
            same_site: c.same_site,
        }
    }
}

impl Cookie {
    #[allow(
        clippy::too_many_arguments,
        reason = "a cookie's fields, all checked together"
    )]
    #[allow(clippy::fn_params_excessive_bools, reason = "a cookie's flags")]
    pub fn new(
        host: &str,
        path: &str,
        name: &str,
        value: &str,
        expiry: Option<i64>,
        secure: bool,
        http_only: bool,
        same_site: SameSite,
    ) -> Result<Self, CookieError> {
        RawCookie {
            host: host.to_owned(),
            path: path.to_owned(),
            name: name.to_owned(),
            value: value.to_owned(),
            expiry,
            secure,
            http_only,
            same_site,
        }
        .try_into()
    }

    pub fn host(&self) -> &str {
        &self.host
    }
    pub fn path(&self) -> &str {
        &self.path
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn value(&self) -> &str {
        &self.value
    }
    pub const fn expiry(&self) -> Option<i64> {
        self.expiry
    }
    pub const fn secure(&self) -> bool {
        self.secure
    }
    pub const fn http_only(&self) -> bool {
        self.http_only
    }
    pub const fn same_site(&self) -> SameSite {
        self.same_site
    }
    /// For the subdomains too.
    pub fn domain_wide(&self) -> bool {
        self.host.starts_with('.')
    }
}

/// What a file gave: the cookies read, and how many were left out.
#[derive(Debug, Default)]
pub struct Cookies {
    pub list: Vec<Cookie>,
    pub dropped: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CookieFormat {
    /// A browser extension's export (Cookie-Editor, `EditThisCookie`).
    Json,
    /// `cookies.txt`, as curl and wget read it.
    Netscape,
}

/// Reads a cookie file of either form (JSON starts with `[` or `{`).
pub fn parse_cookies(text: &str) -> Result<Cookies, CookieFileError> {
    if text.len() > COOKIE_BYTES_MAX {
        return Err(CookieFileError::TooLarge);
    }
    let trimmed = text.trim_start_matches('\u{feff}').trim_start();
    let found = if trimmed.starts_with(['[', '{']) {
        from_json(trimmed)?
    } else {
        from_netscape(trimmed)
    };
    if found.list.len() > COOKIES_MAX {
        return Err(CookieFileError::TooMany);
    }
    if found.list.is_empty() {
        return Err(CookieFileError::NotCookies);
    }
    Ok(found)
}

fn from_json(text: &str) -> Result<Cookies, CookieFileError> {
    let value: Value = serde_json::from_str(text).map_err(|_| CookieFileError::NotCookies)?;
    // An extension's list, or a browser automation's saved state with one.
    let items = value
        .as_array()
        .or_else(|| value.get("cookies").and_then(Value::as_array))
        .ok_or(CookieFileError::NotCookies)?;
    let mut out = Cookies::default();
    for item in items {
        match json_cookie(item) {
            Some(c) => out.list.push(c),
            None => out.dropped += 1,
        }
    }
    Ok(out)
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "checked against the latest real expiry"
)]
fn json_cookie(v: &Value) -> Option<Cookie> {
    let text = |k: &str| v.get(k).and_then(Value::as_str);
    let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
    let domain = text("domain")?;
    let host = match v.get("hostOnly").and_then(Value::as_bool) {
        Some(true) => domain.trim_start_matches('.').to_owned(),
        Some(false) if !domain.starts_with('.') => format!(".{domain}"),
        _ => domain.to_owned(),
    };
    let seconds = v
        .get("expirationDate")
        .or_else(|| v.get("expires"))
        .and_then(Value::as_f64)
        .filter(|e| *e > 0.0 && *e <= EXPIRY_MAX_F64);
    let expiry = if flag("session") {
        None
    } else {
        seconds.map(|e| e as i64)
    };
    let same_site = match text("sameSite").map(str::to_ascii_lowercase).as_deref() {
        Some("no_restriction" | "none") => SameSite::None,
        Some("lax") => SameSite::Lax,
        Some("strict") => SameSite::Strict,
        _ => SameSite::Unset,
    };
    Cookie::new(
        &host,
        text("path").unwrap_or("/"),
        text("name")?,
        text("value")?,
        expiry,
        flag("secure"),
        flag("httpOnly"),
        same_site,
    )
    .ok()
}

/// The prefix curl writes before the domain of an HTTP-only cookie.
const HTTP_ONLY: &str = "#HttpOnly_";

fn from_netscape(text: &str) -> Cookies {
    let mut out = Cookies::default();
    for line in text.lines() {
        let (line, http_only) = match line.strip_prefix(HTTP_ONLY) {
            Some(rest) => (rest, true),
            None => (line, false),
        };
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        match netscape_cookie(line, http_only) {
            Some(c) => out.list.push(c),
            None => out.dropped += 1,
        }
    }
    out
}

fn netscape_cookie(line: &str, http_only: bool) -> Option<Cookie> {
    let f: Vec<&str> = line.split('\t').collect();
    let [domain, wide, path, secure, expiry, name, value] = f.as_slice() else {
        return None;
    };
    let yes = |s: &str| s.eq_ignore_ascii_case("TRUE");
    let host = if yes(wide) && !domain.starts_with('.') {
        format!(".{domain}")
    } else {
        (*domain).to_owned()
    };
    let expiry: i64 = expiry.parse().ok()?;
    Cookie::new(
        &host,
        path,
        name,
        value,
        (expiry > 0).then_some(expiry),
        yes(secure),
        http_only,
        SameSite::Unset,
    )
    .ok()
}

pub(super) fn cookie_json_value(c: &Cookie) -> Value {
    json!({
        "domain": c.host,
        "hostOnly": !c.domain_wide(),
        "path": c.path,
        "secure": c.secure,
        "httpOnly": c.http_only,
        "sameSite": match c.same_site {
            SameSite::None => "no_restriction",
            SameSite::Lax => "lax",
            SameSite::Strict => "strict",
            SameSite::Unset => "unspecified",
        },
        "session": c.expiry.is_none(),
        "expirationDate": c.expiry,
        "name": c.name,
        "value": c.value,
    })
}

/// `cookies` as a file of `format`.
pub fn cookie_file(cookies: &[Cookie], format: CookieFormat) -> String {
    match format {
        CookieFormat::Json => {
            let list: Vec<Value> = cookies.iter().map(cookie_json_value).collect();
            let mut text = serde_json::to_string_pretty(&list).unwrap_or_default();
            text.push('\n');
            text
        }
        CookieFormat::Netscape => {
            let mut text = String::from("# Netscape HTTP Cookie File\n");
            let b = |v: bool| if v { "TRUE" } else { "FALSE" };
            for c in cookies {
                let prefix = if c.http_only { HTTP_ONLY } else { "" };
                let _ = writeln!(
                    text,
                    "{prefix}{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    c.host,
                    b(c.domain_wide()),
                    c.path,
                    b(c.secure),
                    c.expiry.unwrap_or(0),
                    c.name,
                    c.value
                );
            }
            text
        }
    }
}

#[cfg(test)]
#[path = "cookies_tests.rs"]
mod tests;
