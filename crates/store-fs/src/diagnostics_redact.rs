//! Strict redaction for diagnostic reports and logs.
//!
//! Strips API keys, auth headers, passwords, cookies, TOTP secrets, WireGuard
//! keys, proxy credentials, home directory usernames, and public IPv4/IPv6
//! addresses while preserving RFC1918/loopback addresses and version numbers.

#[path = "diagnostics_redact_blocks.rs"]
mod blocks;
#[path = "diagnostics_redact_ip.rs"]
mod ip;

const REDACTED: &str = "<redacted>";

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
    "key",
    "apikey",
    "authorization",
    "cookie",
    "credential",
    "credentials",
    "privatekey",
    "presharedkey",
    "totp",
    "totpsecret",
    "session_id",
    "sessionid",
];

/// Standalone token prefixes (lowercase) that always identify API keys or tokens.
/// AWS `akia`/`asia` and standalone JWT `eyj` are validated in `ip::is_prefixed_secret`.
const KEY_PREFIXES: &[&str] = &[
    "anclav-proxy-",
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

/// Redacts multi-line PEM private key blocks and all sensitive line values.
#[must_use]
pub fn sanitize(text: &str) -> String {
    let stripped = blocks::strip_pem_private_keys(text);
    let mut out = String::with_capacity(stripped.len());
    for chunk in stripped.split_inclusive('\n') {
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
    let step = blocks::redact_line_headers(line);
    // Before anything else reads the line by its punctuation: a password may hold any.
    let step = ip::redact_url_creds(&step);
    let step = ip::redact_home_paths(&step);
    let step = blocks::redact_json_secrets(&step);
    let step = redact_kv_and_tokens(&step);
    let step = ip::redact_prefixed_tokens(&step, KEY_PREFIXES, MIN_PREFIX_KEY_LEN);
    let step = ip::redact_public_ipv6(&step);
    ip::redact_public_ipv4(&step)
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
                out.push_str(chunk);
                hide_next = true;
                continue;
            }
        }
        if hide_next && !word.is_empty() {
            if is_auth_scheme_word(word) {
                out.push_str(chunk);
                continue;
            }
            out.push_str(REDACTED);
            out.push_str(trailing_punct(word));
            out.push_str(space);
            hide_next = false;
            continue;
        }
        hide_next = false;
        if is_auth_scheme_word(word) {
            out.push_str(chunk);
            hide_next = true;
            continue;
        }
        if let Some(stem) = word.strip_suffix([':', '='])
            && is_secret_key(trailing_assign_key(stem))
        {
            out.push_str(&redact_single_word(stem));
            out.push_str(&chunk[stem.len()..]);
            hide_next = true;
            continue;
        }
        let lower = word.to_ascii_lowercase();
        let bare = lower.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-');
        if !lower.contains(['=', ':']) && is_secret_key(bare) && lower == bare {
            out.push_str(chunk);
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
    let core = word
        .trim_matches(['"', '\'', '(', ')', '[', ']', ',', ';', '`', '.'])
        .trim_end_matches([':', '/']);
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
    let Some(q) = after.chars().next().filter(|&c| c == '"' || c == '\'') else {
        return (after.find(VAL_DELIMS).unwrap_or(after.len()), None);
    };
    let closed = if q == '"' {
        blocks::find_unescaped_quote(after, 1).map(|i| i + 1)
    } else {
        after[1..].find('\'').map(|i| i + 2)
    };
    let end = closed.unwrap_or_else(|| after[1..].find(VAL_DELIMS).map_or(after.len(), |i| i + 1));
    (end, Some(q))
}

/// Redacts compound `key=val`, `key:val`, query/fragment pairs, JSON numeric
/// secrets (`{"id":1,"totp":482910}`), nested `env:api_key=val`, or `ANY=sk-...`.
fn redact_assignment_piece(piece: &str) -> String {
    let mut out = String::with_capacity(piece.len());
    let (mut emitted, mut scan) = (0, 0);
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
            if let Some(q) = quote {
                out.push(q);
            }
            out.push_str(REDACTED);
            if let Some(q) = quote
                && val.len() >= 2
                && val.ends_with(q)
            {
                out.push(q);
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

#[cfg(test)]
#[path = "diagnostics_redact_pem_tests.rs"]
mod pem_and_query_tests;
