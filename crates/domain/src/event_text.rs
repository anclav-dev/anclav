//! Text an event may keep: whatever could be a secret is cut out of it first.
//! Events take their words from errors and reports that should hold no secret
//! already; this is the second wall, so a mistake there never reaches a file.

use crate::shown;

/// Words of a secret's name before `=` or `:` (`password=…`, `token: …`).
const SECRET_NAMES: &[&str] = &[
    "password",
    "passwd",
    "pass",
    "pwd",
    "secret",
    "token",
    "key",
    "apikey",
    "api_key",
    "api-key",
    "authorization",
    "bearer",
    "cookie",
    "session",
];

/// Whether a lowercase field or flag name denotes a secret value.
pub(crate) fn is_secret_name(name: &str) -> bool {
    SECRET_NAMES
        .iter()
        .any(|s| name == *s || name.ends_with(&format!("_{s}")) || name.ends_with(&format!("-{s}")))
}
/// Prefixes of the providers' keys.
const KEY_PREFIXES: &[&str] = &["sk-", "sk_", "pk-", "ghp_", "gho_", "github_pat_", "xox", "aiza"];
/// A run of key-like characters at least this long with letters and digits
/// reads as a token (keys, base64), never as a word.
const TOKEN_MIN: usize = 24;
const HIDDEN: &str = "…";

/// `text` with its secrets replaced by «…»: a URL's or a proxy line's login,
/// the value after a secret's name, a provider's key, any long token.
pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut hide_next = false;
    for word in text.split_inclusive(char::is_whitespace) {
        let body = word.trim_end_matches(char::is_whitespace);
        let space = &word[body.len()..];
        // `Authorization: Bearer <token>`: the scheme's name stays, its value goes.
        let scheme = matches!(body.to_ascii_lowercase().as_str(), "bearer" | "basic");
        if hide_next && !body.is_empty() && !scheme {
            out.push_str(HIDDEN);
            out.push_str(space);
            hide_next = false;
            continue;
        }
        let (cleaned, names_secret) = word_redacted(body);
        hide_next = names_secret;
        out.push_str(&cleaned);
        out.push_str(space);
    }
    out
}

/// `text` as a terminal may show it, its secrets cut out first: one line,
/// hidden characters written out (see [`shown`]).
pub fn redacted_shown(text: &str) -> String {
    shown(redact(text).trim())
}

/// One word without its secrets, and whether it names a secret whose value is
/// the next word (`password: hunter2`, `Bearer abc`).
fn word_redacted(word: &str) -> (String, bool) {
    let lower = word.to_ascii_lowercase();
    let bare = lower.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-');
    if is_secret_name(bare) && (lower.ends_with(':') || lower.ends_with('=') || bare == "bearer") {
        return (word.to_owned(), true);
    }
    if let Some(at) = named_value(&lower) {
        return (format!("{}{HIDDEN}", &word[..at]), false);
    }
    if let Some(cleaned) = url_login(word) {
        return (cleaned, false);
    }
    if let Some(cleaned) = proxy_line(word) {
        return (cleaned, false);
    }
    let core = word.trim_matches(|c: char| matches!(c, '"' | '\'' | '(' | ')' | '[' | ']' | ',' | ';' | '`'));
    if looks_like_key(core) {
        return (word.replacen(core, HIDDEN, 1), false);
    }
    (word.to_owned(), false)
}

/// Where the value starts in `name=value` or `name:value` when the name is a
/// secret's (also `x-api-key=`, `"token":"…"`).
fn named_value(lower: &str) -> Option<usize> {
    let sep = lower.find(['=', ':'])?;
    let name = lower[..sep].trim_matches(|c: char| !c.is_ascii_alphanumeric());
    let value = &lower[sep + 1..];
    (is_secret_name(name) && !value.is_empty()).then_some(sep + 1)
}

/// `scheme://user:pass@host` → `scheme://…@host`.
fn url_login(word: &str) -> Option<String> {
    let start = word.find("://")? + 3;
    let rest = &word[start..];
    let end = rest.find('/').unwrap_or(rest.len());
    let at = rest[..end].rfind('@')?;
    Some(format!("{}{HIDDEN}{}", &word[..start], &rest[at..]))
}

/// A proxy line: `host:port:user:pass` → `host:port:…`, `user:pass@host:port`
/// → `…@host:port`.
fn proxy_line(word: &str) -> Option<String> {
    if word.contains("://") {
        return None;
    }
    if let Some(at) = word.rfind('@')
        && word[..at].contains(':')
    {
        return Some(format!("{HIDDEN}{}", &word[at..]));
    }
    let parts: Vec<&str> = word.split(':').collect();
    let port = parts.get(1)?;
    (parts.len() >= 4 && !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()))
        .then(|| format!("{}:{port}:{HIDDEN}", parts[0]))
}

fn looks_like_key(word: &str) -> bool {
    let lower = word.to_ascii_lowercase();
    if KEY_PREFIXES.iter().any(|p| lower.starts_with(p)) && word.len() >= 12 {
        return true;
    }
    let keyish = word
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+' | '=' | '.'));
    keyish
        && word.len() >= TOKEN_MIN
        && word.chars().any(|c| c.is_ascii_digit())
        && word.chars().any(|c| c.is_ascii_alphabetic())
}
