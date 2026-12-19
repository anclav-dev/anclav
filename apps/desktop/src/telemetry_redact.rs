//! Strict PII and secret redaction for user-submitted error reports.
//!
//! Runs `anclav_store_fs::diagnostics::sanitize` first, then additionally scrubs
//! Windows home paths (`C:\Users\<name>`), all non-loopback `IPv4` and `IPv6`
//! addresses (including ULA and link-local), emails, URL query keys, and
//! prefixed tokens (`anclav-proxy-`, `sk-`, `ghp_`, `AIza`, `xox`), with
//! UTF-8-safe truncation.

use std::net::{Ipv4Addr, Ipv6Addr};

/// Maximum characters kept for redacted error-report detail text.
pub const MAX_DETAIL_CHARS: usize = 4096;
const PRE_REDACT_MAX_CHARS: usize = 65_536;

/// Scrubs home paths, `IPv4`/`IPv6` addresses (except `127.0.0.1`, `::1`, `::`),
/// emails, `Bearer` tokens, URL query secrets, and common API keys from `text`.
pub fn redact_text(text: &str) -> String {
    let bounded = truncate_chars(text, PRE_REDACT_MAX_CHARS);
    let step = anclav_store_fs::diagnostics::sanitize(&bounded);
    let step = scan_replace(&step, match_win_home_path);
    let step = scan_replace(&step, match_extra_token);
    let step = scan_replace(&step, match_email);
    let step = scan_replace(&step, match_non_loopback_ipv6);
    scan_replace(&step, match_non_loopback_ipv4)
}

/// Redacts `text` and truncates cleanly on a UTF-8 boundary to `<= max_chars`.
pub fn redact_bounded(text: &str, max_chars: usize) -> String {
    truncate_chars(&redact_text(text), max_chars)
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let Some((cut, _)) = text.char_indices().nth(max_chars) else {
        return text.to_owned();
    };
    let end = text
        .char_indices()
        .nth(max_chars.saturating_sub(1))
        .map_or(cut, |(i, _)| i);
    format!("{}…", &text[..end])
}

fn scan_replace(text: &str, mut f: impl FnMut(&str, usize) -> Option<(usize, String)>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        if let Some((end, repl)) = f(text, i) {
            out.push_str(&repl);
            i = end;
            continue;
        }
        let ch = text[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn prev_char(text: &str, i: usize) -> Option<char> {
    (i > 0).then(|| text[..i].chars().next_back()).flatten()
}

fn match_win_home_path(text: &str, i: usize) -> Option<(usize, String)> {
    let b = text.as_bytes();
    let ok = b[i].is_ascii_alphabetic()
        && i + 9 <= b.len()
        && (b[i + 1..i + 9].eq_ignore_ascii_case(b":\\users\\")
            || b[i + 1..i + 9].eq_ignore_ascii_case(b":/users/"));
    if !ok {
        return None;
    }
    let after = &text[i + 9..];
    let seg_end = after
        .find(|c: char| {
            c.is_whitespace() || matches!(c, '/' | '\\' | '"' | '\'' | ':' | ',' | ';' | ')' | ']' | '}')
        })
        .unwrap_or(after.len());
    let seg = &after[..seg_end];
    let user = if seg.is_empty() || seg == "<user>" {
        seg
    } else {
        "<user>"
    };
    Some((i + 9 + seg_end, format!("{}{user}", &text[i..i + 9])))
}

fn match_extra_token(text: &str, i: usize) -> Option<(usize, String)> {
    if prev_char(text, i).is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return None;
    }
    let b = text.as_bytes();
    let mut end = i;
    while end < b.len()
        && (b[end].is_ascii_alphanumeric() || matches!(b[end], b'_' | b'-' | b'.' | b'/' | b':'))
    {
        end += 1;
    }
    while end > i && matches!(b[end - 1], b'.' | b'/' | b':') {
        end -= 1;
    }
    let tok = &text[i..end];
    let lower = tok.to_ascii_lowercase();
    let secret = (lower.starts_with("anclav-proxy-") && tok.len() > "anclav-proxy-".len())
        || (tok.len() >= 8
            && (tok.starts_with("sk-")
                || tok.starts_with("ghp_")
                || tok.starts_with("AIza")
                || (tok.starts_with("xox") && tok.bytes().any(|c| c == b'-' || c.is_ascii_digit()))));
    secret.then(|| (end, "<redacted>".to_owned()))
}

fn is_email_local(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'%' | b'+' | b'-')
}

fn match_email(text: &str, i: usize) -> Option<(usize, String)> {
    let b = text.as_bytes();
    if !is_email_local(b[i]) || (i > 0 && is_email_local(b[i - 1])) {
        return None;
    }
    let mut l_end = i;
    while l_end < b.len() && is_email_local(b[l_end]) {
        l_end += 1;
    }
    if b.get(l_end) != Some(&b'@') || text[i..l_end].starts_with('.') {
        return None;
    }
    let mut d_end = l_end + 1;
    while d_end < b.len() && (b[d_end].is_ascii_alphanumeric() || matches!(b[d_end], b'.' | b'-')) {
        d_end += 1;
    }
    while d_end > l_end + 1 && matches!(b[d_end - 1], b'.' | b'-') {
        d_end -= 1;
    }
    let dom = &text[l_end + 1..d_end];
    let valid = dom.contains('.')
        && dom
            .split('.')
            .all(|l| !l.is_empty() && !l.starts_with('-') && !l.ends_with('-'))
        && dom
            .rsplit('.')
            .next()
            .is_some_and(|t| t.len() >= 2 && t.bytes().all(|c| c.is_ascii_alphabetic()));
    valid.then(|| (d_end, "<email>".to_owned()))
}

fn match_non_loopback_ipv6(text: &str, i: usize) -> Option<(usize, String)> {
    let b = text.as_bytes();
    if (!b[i].is_ascii_hexdigit() && b[i] != b':')
        || prev_char(text, i).is_some_and(|c| c.is_ascii_alphanumeric() || c == '.')
    {
        return None;
    }
    let mut end = i;
    while end < b.len() && (b[end].is_ascii_hexdigit() || b[end] == b':' || b[end] == b'.') {
        end += 1;
    }
    while end > i {
        let s = &text[i..end];
        if s.ends_with('.') || (s.ends_with(':') && !s.ends_with("::")) {
            end -= 1;
        } else {
            break;
        }
    }
    let next_ok = match text[end..].chars().next() {
        None => true,
        Some('.') => !text[end + 1..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric()),
        Some(c) => !c.is_ascii_alphanumeric(),
    };
    if !next_ok {
        return None;
    }
    let cand = &text[i..end];
    let (v6, ip_len) = parse_ipv6_cand(cand)?;
    (v6 != Ipv6Addr::LOCALHOST && v6 != Ipv6Addr::UNSPECIFIED).then(|| (i + ip_len, "<ip>".to_owned()))
}

fn parse_ipv6_cand(cand: &str) -> Option<(Ipv6Addr, usize)> {
    if cand.bytes().filter(|&c| c == b':').count() < 2 {
        return None;
    }
    if let Ok(v6) = cand.parse::<Ipv6Addr>() {
        return Some((v6, cand.len()));
    }
    if let Some((addr, port)) = cand.rsplit_once(':')
        && port.parse::<u16>().is_ok()
        && let Ok(v6) = addr.parse::<Ipv6Addr>()
    {
        return Some((v6, addr.len()));
    }
    None
}

fn match_non_loopback_ipv4(text: &str, i: usize) -> Option<(usize, String)> {
    let b = text.as_bytes();
    if !b[i].is_ascii_digit() || prev_char(text, i).is_some_and(|c| c.is_ascii_alphanumeric() || c == '.') {
        return None;
    }
    let (mut pos, mut octets) = (i, [0u8; 4]);
    for (idx, slot) in octets.iter_mut().enumerate() {
        let start = pos;
        while pos < b.len() && b[pos].is_ascii_digit() && pos - start < 3 {
            pos += 1;
        }
        *slot = (pos > start)
            .then(|| text[start..pos].parse::<u8>().ok())
            .flatten()?;
        if idx < 3 && b.get(pos) != Some(&b'.') {
            return None;
        }
        pos += usize::from(idx < 3);
    }
    let next_ok = match text[pos..].chars().next() {
        None => true,
        Some('.') => !text[pos + 1..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric()),
        Some(c) => !c.is_ascii_alphanumeric(),
    };
    (next_ok && Ipv4Addr::from(octets) != Ipv4Addr::LOCALHOST).then(|| (pos, "<ip>".to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_paths_ips_emails_tokens_and_truncates_utf8() {
        let raw = "err in /Users/alice/app, /home/bob/.config, C:\\Users\\carol\\file \
                   from 192.168.1.44 and 203.0.113.9 (local 127.0.0.1:8080 v0.3.9) \
                   by dev+ops@example.org Authorization: Bearer secret_jwt_99 \
                   sk-test123456 ghp_abcdef123456 AIzaSyTest12345 xoxb-12345-67890";
        let out = redact_text(raw);
        for leaked in [
            "alice",
            "bob",
            "carol",
            "192.168.1.44",
            "203.0.113.9",
            "dev+ops@example.org",
            "secret_jwt_99",
            "sk-test123456",
            "ghp_abcdef123456",
            "AIzaSyTest12345",
            "xoxb-12345-67890",
        ] {
            assert!(!out.contains(leaked), "leaked {leaked:?} in {out}");
        }
        assert!(
            out.contains("/Users/<user>/app") && out.contains("/home/<user>/.config"),
            "{out}"
        );
        assert!(
            out.contains("C:\\Users\\<user>\\file") && out.contains("127.0.0.1:8080"),
            "{out}"
        );
        assert!(out.contains("v0.3.9") && out.contains("<email>"), "{out}");

        let truncated = redact_bounded(&"ж".repeat(MAX_DETAIL_CHARS + 500), MAX_DETAIL_CHARS);
        assert_eq!(truncated.chars().count(), MAX_DETAIL_CHARS);
        assert!(truncated.ends_with('…'));
    }

    #[test]
    fn redacts_all_non_loopback_ipv6_including_ula_link_local_and_ports() {
        let raw = "ula fd12:3456:789a::1 ula_port fc00::1:10808 \
                   ll fe80::a8bb:ccff:fedd:eeff%en0 ll_br [fe80::1]:8080 \
                   pub 2001:4860::8888:10808 mapped ::ffff:192.168.1.44 \
                   keep [::1]:8080 and :: and 14:25:36 and aa:bb:cc:dd:ee:ff";
        let out = redact_text(raw);
        for leaked in [
            "fd12:3456:789a::1",
            "fc00::1",
            "fe80::a8bb:ccff:fedd:eeff",
            "a8bb:ccff:fedd:eeff",
            "fe80::1",
            "2001:4860::8888",
            "192.168.1.44",
        ] {
            assert!(!out.contains(leaked), "leaked {leaked:?} in {out}");
        }
        assert!(out.contains("ula <ip> ula_port <ip>:10808"), "{out}");
        assert!(out.contains("ll <ip>%en0 ll_br [<ip>]:8080"), "{out}");
        assert!(out.contains("pub <ip>:10808 mapped <ip>"), "{out}");
        assert!(
            out.contains("keep [::1]:8080 and :: and 14:25:36 and aa:bb:cc:dd:ee:ff"),
            "{out}"
        );
    }

    #[test]
    fn redacts_query_keys_anclav_proxy_and_slash_colon_api_keys() {
        let raw = "GET https://api.example.com/v1?key=secretVal1&custom_key=secretVal2&token=tok3&secret=sec4&ok=1 \
                   tok anclav-proxy-abc123def/sub:42. key sk-abc123/part:99: err";
        let out = redact_text(raw);
        for leaked in [
            "secretVal1",
            "secretVal2",
            "tok3",
            "sec4",
            "abc123def",
            "sub:42",
            "sk-abc123",
            "part:99",
        ] {
            assert!(!out.contains(leaked), "leaked {leaked:?} in {out}");
        }
        assert!(
            out.contains("?key=<redacted>&custom_key=<redacted>&token=<redacted>&secret=<redacted>&ok=1"),
            "{out}"
        );
        assert!(out.contains("tok <redacted>. key <redacted>: err"), "{out}");
    }
}
