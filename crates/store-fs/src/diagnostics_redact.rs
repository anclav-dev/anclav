//! Strict redaction for diagnostic reports and logs.
//!
//! Strips API keys, auth headers, passwords, cookies, TOTP secrets, WireGuard
//! keys, proxy credentials, home directory usernames, and public IPv4/IPv6
//! addresses while preserving RFC1918/loopback addresses and version numbers.

#[path = "diagnostics_redact_ip.rs"]
mod ip;

const REDACTED: &str = "<redacted>";

/// Header prefixes whose entire remainder on the line holds secret material.
const LINE_SECRET_HEADERS: &[&str] = &["set-cookie:", "cookie:", "authorization:", "proxy-authorization:"];

/// Key names (normalized lowercase, `-` mapped to `_`) whose values are
/// secrets in `key=value`, `key: value`, or JSON `"key": "value"` pairs.
const SECRET_KEYS: &[&str] = &[
    "password",
    "passwd",
    "pass",
    "passphrase",
    "pwd",
    "secret",
    "token",
    "apikey",
    "api_key",
    "authorization",
    "cookie",
    "credential",
    "credentials",
    "privatekey",
    "private_key",
    "presharedkey",
    "preshared_key",
    "signing_key",
    "encryption_key",
    "ssh_key",
    "totp",
    "totpsecret",
    "totp_secret",
    "access_token",
    "refresh_token",
    "auth_token",
    "client_secret",
    "session_id",
    "sessionid",
    "secret_key",
    "master_key",
    "disk_key",
    "auth_key",
];

/// Standalone token prefixes (lowercase) that always identify API keys or tokens.
/// AWS `akia`/`asia` and standalone JWT `eyj` are validated in `ip::is_prefixed_secret`.
const KEY_PREFIXES: &[&str] = &[
    "sk-ant-",
    "sk-",
    "sk_",
    "pk-",
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "github_pat_",
    "glpat-",
    "gsk_",
    "xai-",
    "hf_",
    "xoxb-",
    "xoxp-",
    "xoxa-",
    "xoxr-",
    "aiza",
    "akia",
    "asia",
];

/// Delimiters that terminate a preceding key name in compound assignments.
const KEY_DELIMS: &[char] = &[
    ',', ';', '#', '/', '"', '\'', '{', '}', '(', ')', '[', ']', '&', '?', '=', ':',
];

/// Delimiters that terminate an unquoted value in compound assignments.
/// Excludes `/` so base64 secrets (e.g. WireGuard keys) are redacted whole.
const VAL_DELIMS: &[char] = &[',', ';', '#', '"', '\'', '{', '}', '(', ')', '[', ']', '&', '?'];

const MIN_PREFIX_KEY_LEN: usize = 12;

/// Redacts all sensitive values from `text` line by line.
#[must_use]
pub fn sanitize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for chunk in text.split_inclusive('\n') {
        let (line, nl) = chunk.strip_suffix('\n').map_or((chunk, ""), |l| (l, "\n"));
        out.push_str(&sanitize_line(line));
        out.push_str(nl);
    }
    out
}

/// Redacts credentials and public IPs from a proxy URL or endpoint string.
#[must_use]
pub fn redact_proxy_url(raw: &str) -> String {
    sanitize(&ip::redact_url_creds(raw))
}

/// The host build bridge's log lines (ADR 0030): what a machine ran on this
/// computer stays on it, never in a report the person pastes elsewhere.
const HOST_BUILD_MARK: &str = "host-build";
const HOST_BUILD_LEFT_OUT: &str = "host-build: (left out of diagnostics)";

fn sanitize_line(line: &str) -> String {
    if let Some(at) = line.find(HOST_BUILD_MARK) {
        return format!("{}{HOST_BUILD_LEFT_OUT}", &line[..at]);
    }
    let step = redact_line_headers(line);
    // Before anything else reads the line by its punctuation: a password may hold any.
    let step = ip::redact_url_creds(&step);
    let step = ip::redact_home_paths(&step);
    let step = redact_json_secrets(&step);
    let step = redact_kv_and_tokens(&step);
    let step = ip::redact_prefixed_tokens(&step, KEY_PREFIXES, MIN_PREFIX_KEY_LEN);
    let step = ip::redact_public_ipv6(&step);
    ip::redact_public_ipv4(&step)
}

fn redact_line_headers(line: &str) -> String {
    let lower = line.to_ascii_lowercase();
    for header in LINE_SECRET_HEADERS {
        if let Some(pos) = find_boundary(&lower, header) {
            let value_start = pos + header.len();
            let prefix = &line[..value_start];
            let rest = line[value_start..].trim_start();
            if (*header == "authorization:" || *header == "proxy-authorization:")
                && let Some(scheme) = rest
                    .split_whitespace()
                    .next()
                    .filter(|s| s.eq_ignore_ascii_case("bearer") || s.eq_ignore_ascii_case("basic"))
            {
                return format!("{prefix} {scheme} {REDACTED}");
            }
            return format!("{prefix} {REDACTED}");
        }
    }
    line.to_owned()
}

fn find_boundary(haystack: &str, needle: &str) -> Option<usize> {
    let mut offset = 0;
    while let Some(rel) = haystack[offset..].find(needle) {
        let pos = offset + rel;
        let boundary_ok = pos == 0
            || haystack[..pos]
                .chars()
                .next_back()
                .is_some_and(|c| !c.is_ascii_alphanumeric() && c != '_' && c != '-');
        if boundary_ok {
            return Some(pos);
        }
        offset = pos + 1;
    }
    None
}

fn redact_json_secrets(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"'
            && let Some(key_end) = find_unescaped_quote(line, i + 1)
        {
            let key = &line[i + 1..key_end];
            if is_secret_key(key)
                && let Some((colon_pos, val_start, val_end)) = json_string_value(line, key_end + 1)
            {
                out.push_str(&line[i..=colon_pos]);
                out.push_str(&line[colon_pos + 1..val_start]);
                out.push('"');
                out.push_str(REDACTED);
                out.push('"');
                i = val_end + 1;
                continue;
            }
        }
        let ch = line[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn find_unescaped_quote(s: &str, start: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = start;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if bytes[i] == b'"' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn json_string_value(s: &str, after_key: usize) -> Option<(usize, usize, usize)> {
    let bytes = s.as_bytes();
    let mut j = after_key;
    while j < bytes.len() && bytes[j].is_ascii_whitespace() {
        j += 1;
    }
    if j >= bytes.len() || bytes[j] != b':' {
        return None;
    }
    let colon = j;
    j += 1;
    while j < bytes.len() && bytes[j].is_ascii_whitespace() {
        j += 1;
    }
    if j >= bytes.len() || bytes[j] != b'"' {
        return None;
    }
    let end = find_unescaped_quote(s, j + 1)?;
    Some((colon, j, end))
}

fn is_auth_scheme_word(word: &str) -> bool {
    let trimmed = word.trim_matches(['"', '\'', '(', '[', '{', '`', ',', ';', ')', ']', '}']);
    if trimmed.eq_ignore_ascii_case("bearer") || trimmed.eq_ignore_ascii_case("basic") {
        return true;
    }
    if let Some((_, rhs)) = trimmed.rsplit_once(['=', ':']) {
        let rhs_clean = rhs.trim_matches(['"', '\'', '(', '[', '{', '`']);
        return rhs_clean.eq_ignore_ascii_case("bearer") || rhs_clean.eq_ignore_ascii_case("basic");
    }
    false
}

fn redact_kv_and_tokens(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut hide_next = false;
    let mut expect_eq_then_hide = false;
    for chunk in line.split_inclusive(char::is_whitespace) {
        let word = chunk.trim_end_matches(char::is_whitespace);
        let space = &chunk[word.len()..];
        if expect_eq_then_hide {
            expect_eq_then_hide = false;
            if word == "=" || word == ":" {
                out.push_str(word);
                out.push_str(space);
                hide_next = true;
                continue;
            }
        }
        if hide_next && !word.is_empty() {
            if is_auth_scheme_word(word) {
                out.push_str(word);
                out.push_str(space);
                continue;
            }
            let trailing = trailing_punct(word);
            out.push_str(REDACTED);
            out.push_str(trailing);
            out.push_str(space);
            hide_next = false;
            continue;
        }
        hide_next = false;
        if is_auth_scheme_word(word) {
            out.push_str(word);
            out.push_str(space);
            hide_next = true;
            continue;
        }
        if let Some(stem) = word.strip_suffix([':', '='])
            && is_secret_key(trailing_assign_key(stem))
        {
            out.push_str(&redact_single_word(stem));
            out.push_str(&word[stem.len()..]);
            out.push_str(space);
            hide_next = true;
            continue;
        }
        let lower = word.to_ascii_lowercase();
        let bare = lower.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-');
        if !lower.contains(['=', ':']) && is_secret_key(bare) && lower == bare {
            out.push_str(word);
            out.push_str(space);
            expect_eq_then_hide = true;
            continue;
        }
        out.push_str(&redact_single_word(word));
        out.push_str(space);
    }
    out
}

fn redact_single_word(word: &str) -> String {
    if word.contains('=') || word.contains(':') {
        let step = ip::redact_bare_proxy_word(word).unwrap_or_else(|| word.to_owned());
        let piece = redact_assignment_piece(&step);
        if piece != word {
            return piece;
        }
    }
    let core = word.trim_matches(['"', '\'', '(', ')', '[', ']', ',', ';', '`', '.']);
    if has_secret_prefix(core) {
        return word.replacen(core, REDACTED, 1);
    }
    word.to_owned()
}

fn trailing_assign_key(seg: &str) -> &str {
    let stripped = seg.trim_end_matches(['"', '\'']);
    let start = stripped.rfind(KEY_DELIMS).map_or(0, |i| i + 1);
    &stripped[start..]
}

fn assignment_value_span(after: &str) -> (usize, Option<char>) {
    let quote = match after.as_bytes().first() {
        Some(b'"') => Some('"'),
        Some(b'\'') => Some('\''),
        _ => None,
    };
    if let Some(q) = quote {
        let closed = if q == '"' {
            find_unescaped_quote(after, 1).map(|i| i + 1)
        } else {
            after[1..].find('\'').map(|i| i + 2)
        };
        let end = closed.unwrap_or_else(|| after[1..].find(VAL_DELIMS).map_or(after.len(), |i| i + 1));
        return (end, Some(q));
    }
    (after.find(VAL_DELIMS).unwrap_or(after.len()), None)
}

/// Redacts compound `key=val`, `key:val`, query/fragment pairs, JSON numeric
/// secrets (`{"id":1,"totp":482910}`), nested `env:api_key=val`, or `ANY=sk-...`.
fn redact_assignment_piece(piece: &str) -> String {
    let mut out = String::with_capacity(piece.len());
    let mut emitted = 0;
    let mut scan = 0;
    while let Some(rel) = piece[scan..].find(['=', ':']) {
        let sep = scan + rel;
        let key = trailing_assign_key(&piece[scan..sep]);
        let after = &piece[sep + 1..];
        let (val_end_rel, quote) = assignment_value_span(after);
        let val = &after[..val_end_rel];
        let val_core = quote.map_or(val, |q| {
            let s = val.strip_prefix(q).unwrap_or(val);
            s.strip_suffix(q).unwrap_or(s)
        });
        if !val_core.is_empty() && val_core != REDACTED && (is_secret_key(key) || has_secret_prefix(val_core))
        {
            out.push_str(&piece[emitted..=sep]);
            match quote {
                Some(q) => {
                    out.push(q);
                    out.push_str(REDACTED);
                    if val.len() >= 2 && val.ends_with(q) {
                        out.push(q);
                    }
                }
                None => out.push_str(REDACTED),
            }
            emitted = sep + 1 + val_end_rel;
            scan = emitted;
        } else {
            scan = sep + 1;
        }
    }
    out.push_str(&piece[emitted..]);
    out
}

fn is_secret_key(raw: &str) -> bool {
    let norm = raw.to_ascii_lowercase().replace('-', "_");
    !norm.is_empty()
        && SECRET_KEYS
            .iter()
            .any(|k| norm == *k || norm.ends_with(&format!("_{k}")))
}

fn has_secret_prefix(token: &str) -> bool {
    ip::is_prefixed_secret(token, KEY_PREFIXES, MIN_PREFIX_KEY_LEN)
}

fn trailing_punct(s: &str) -> &str {
    let trimmed = s.trim_end_matches([',', ';', ')', ']', '}', '"', '\'']);
    &s[trimmed.len()..]
}

#[cfg(test)]
#[path = "diagnostics_redact_tests.rs"]
mod tests;
