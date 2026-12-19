//! PEM private key block, HTTP header, and JSON string redaction helpers.

use super::{REDACTED, is_secret_key};

/// Header prefixes whose entire remainder on the line holds secret material.
const LINE_SECRET_HEADERS: &[&str] = &["set-cookie:", "cookie:", "authorization:", "proxy-authorization:"];

/// Strips multi-line `-----BEGIN ... PRIVATE KEY-----` through
/// `-----END ... PRIVATE KEY-----` (and unclosed private key blocks to EOF).
pub(super) fn strip_pem_private_keys(text: &str) -> String {
    const BEGIN: &str = "-----BEGIN ";
    const END: &str = "-----END ";
    const DASHES: &str = "-----";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(b) = rest.find(BEGIN) {
        let head = &rest[b..];
        let header = &head[BEGIN.len()..head.find('\n').unwrap_or(head.len())];
        if !header.contains("PRIVATE KEY") || !header.contains(DASHES) {
            out.push_str(&rest[..b + BEGIN.len()]);
            rest = &rest[b + BEGIN.len()..];
            continue;
        }
        out.push_str(&rest[..b]);
        out.push_str(REDACTED);
        let mut scan = BEGIN.len();
        rest = "";
        while let Some(rel) = head[scan..].find(END) {
            let e = scan + rel;
            let end_line = &head[e..e + head[e..].find('\n').unwrap_or(head.len() - e)];
            if let Some(pk) = end_line[END.len()..].find("PRIVATE KEY")
                && let Some(d) = end_line[END.len() + pk..].find(DASHES)
            {
                rest = &head[e + END.len() + pk + d + DASHES.len()..];
                break;
            }
            scan = e + END.len();
        }
    }
    out.push_str(rest);
    out
}

pub(super) fn redact_line_headers(line: &str) -> String {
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

pub(super) fn redact_json_secrets(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"'
            && let Some(key_end) = find_unescaped_quote(line, i + 1)
        {
            let key = &line[i + 1..key_end];
            if is_secret_key(key)
                && let Some((val_start, val_end)) = json_string_value(line, key_end + 1)
            {
                out.push_str(&line[i..val_start]);
                out.push_str("\"<redacted>\"");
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

pub(super) fn find_unescaped_quote(s: &str, start: usize) -> Option<usize> {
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

fn json_string_value(s: &str, after_key: usize) -> Option<(usize, usize)> {
    let bytes = s.as_bytes();
    let mut j = after_key;
    while j < bytes.len() && bytes[j].is_ascii_whitespace() {
        j += 1;
    }
    if bytes.get(j) != Some(&b':') {
        return None;
    }
    j += 1;
    while j < bytes.len() && bytes[j].is_ascii_whitespace() {
        j += 1;
    }
    if bytes.get(j) != Some(&b'"') {
        return None;
    }
    Some((j, find_unescaped_quote(s, j + 1)?))
}
