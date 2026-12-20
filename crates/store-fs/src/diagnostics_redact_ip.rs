//! Public IPv4/IPv6, home-path username, and URL credential redaction helpers.
//!
//! Redacts non-RFC1918, non-loopback, non-link-local IPv4 addresses and
//! non-local IPv6 addresses to `<ip>` while preserving version numbers such as
//! `6.15.0`, `2.12.5`, or `v1.2.3.4`.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::str::FromStr;

use anclav_domain::{IpClass, classify_ip};

const REDACTED: &str = "<redacted>";
const REDACTED_IP: &str = "<ip>";
const REDACTED_USER: &str = "<user>";

const HOME_PREFIXES: &[&str] = &["/users/", "/home/", "\\\\users\\\\", "\\users\\", "\\users/", "/users\\\\", "/users\\"];

/// Replaces `/Users/<name>`, `/home/<name>`, `\Users\<name>`, mixed-slash, and
/// JSON-escaped `\\Users\\<name>` (ASCII-case-insensitive) with `<prefix><user>`,
/// honoring `ANCLAV_WIN_HOME_WSL`'s basename for multi-word Windows usernames.
pub(super) fn redact_home_paths(line: &str) -> String {
    let win_home = std::env::var("ANCLAV_WIN_HOME_WSL").ok();
    redact_home_paths_with(line, win_home.as_deref())
}

fn redact_home_paths_with(line: &str, win_home_wsl: Option<&str>) -> String {
    let exact = win_home_wsl
        .and_then(|p| p.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next())
        .filter(|s| !s.is_empty());
    HOME_PREFIXES.iter().fold(line.to_owned(), |cur, p| replace_path_segment_ci(&cur, p, exact))
}

fn is_home_delim(c: char) -> bool {
    c.is_whitespace() || matches!(c, '/' | '\\' | '"' | '\'' | ':' | ',' | ';' | ')' | ']' | '}' | '>')
}

fn replace_path_segment_ci(input: &str, prefix_lower: &str, exact_user: Option<&str>) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    let plen = prefix_lower.len();
    while let Some(idx) = find_ascii_ci(rest, prefix_lower) {
        out.push_str(&rest[..idx + plen]);
        let after = &rest[idx + plen..];
        if let Some(tail) = after.strip_prefix(REDACTED_USER) {
            out.push_str(REDACTED_USER);
            rest = tail;
            continue;
        }
        let exact_end = exact_user.and_then(|name| {
            let (cand, tail) = after.split_at_checked(name.len())?;
            let bounded = tail.chars().next().is_none_or(is_home_delim);
            (cand.eq_ignore_ascii_case(name) && bounded).then_some(name.len())
        });
        let seg_end = exact_end.unwrap_or_else(|| after.find(is_home_delim).unwrap_or(after.len()));
        let seg = &after[..seg_end];
        out.push_str(if seg.is_empty() { seg } else { REDACTED_USER });
        rest = &after[seg_end..];
    }
    out.push_str(rest);
    out
}

fn find_ascii_ci(haystack: &str, needle_lower: &str) -> Option<usize> {
    let (hb, nb) = (haystack.as_bytes(), needle_lower.as_bytes());
    if nb.is_empty() || hb.len() < nb.len() {
        return None;
    }
    (0..=hb.len() - nb.len()).find(|&i| {
        haystack.is_char_boundary(i)
            && hb[i..i + nb.len()].iter().zip(nb).all(|(a, b)| a.to_ascii_lowercase() == *b)
    })
}

/// Redacts the userinfo of every `scheme://userinfo@host` in `line`. The URL
/// runs to the next whitespace: a password, as people paste it, may hold any of
/// `, ' ) ] " / ? # @ %` unencoded. Its userinfo ends at the LAST `@` in the
/// URL that a host can follow (a letter, a digit, `[`, `_`): an `@` in a path
/// or a query then redacts more than needed, which hides nothing secret;
/// stopping at an earlier character would print the password. A password with
/// a space (`user:pa ss@host`) leaves `user:pa` with no `@` before the space:
/// the URL then runs on to the next such `@` in the same value.
pub(super) fn redact_url_creds(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(idx) = rest.find("://") {
        let after_scheme = idx + 3;
        out.push_str(&rest[..after_scheme]);
        let tail = &rest[after_scheme..];
        let url_end = url_end(tail);
        let url = &tail[..url_end];
        if let Some(at) = userinfo_end(url) {
            out.push_str(REDACTED);
            out.push_str(&url[at..]);
        } else {
            out.push_str(url);
        }
        rest = &tail[url_end..];
    }
    out.push_str(rest);
    out
}

/// Where the URL that `tail` (what follows `://`) starts ends: at the next
/// whitespace, unless what comes before it looks like `user:pass` cut short by
/// a space; then at the whitespace after the last host-like `@` in the same
/// value (before a quote, a line's end or another `://`).
fn url_end(tail: &str) -> usize {
    let word = tail.find(char::is_whitespace).unwrap_or(tail.len());
    let first = &tail[..word];
    // `user:pass` cut short, not `host:port` (nor a path, nor whole userinfo).
    let cut_short = first
        .rsplit_once(':')
        .is_some_and(|(_, after)| !after.is_empty() && !after.bytes().all(|b| b.is_ascii_digit()));
    if word == tail.len() || userinfo_end(first).is_some() || !cut_short || first.contains('/') {
        return word;
    }
    let value_end = ['"', '\'', '\n']
        .iter()
        .filter_map(|c| tail.find(*c))
        .chain(tail.find("://"))
        .min()
        .unwrap_or(tail.len());
    let Some(at) = userinfo_end(&tail[..value_end]) else {
        return word;
    };
    tail[at..]
        .find(char::is_whitespace)
        .map_or(tail.len(), |end| at + end)
}

/// Where the userinfo of `url` (what follows `://`) ends: its last `@` that a
/// host can follow.
fn userinfo_end(url: &str) -> Option<usize> {
    url.char_indices().rev().filter_map(|(i, c)| (c == '@').then_some(i)).find(|&at| {
        url[at + 1..].chars().next().is_some_and(|c| c.is_alphanumeric() || c == '[' || c == '_')
    })
}

/// Redacts bare proxy credentials (`user:pass@host:port` or `host:port:user:pass`).
pub(super) fn redact_bare_proxy_word(word: &str) -> Option<String> {
    if word.contains("://") || word.contains("::") || word.starts_with('[') {
        return None;
    }
    if let Some(at) = word.rfind('@')
        && word[..at].contains(':')
        && !word[..at].starts_with(REDACTED)
    {
        return Some(format!("{REDACTED}{}", &word[at..]));
    }
    let parts: Vec<&str> = word.split(':').collect();
    let port = parts.get(1)?;
    let host_looks_valid = parts[0].contains('.') || parts[0].eq_ignore_ascii_case("localhost");
    (parts.len() == 4
        && host_looks_valid
        && port.parse::<u16>().is_ok()
        && !parts[2].is_empty()
        && !parts[3].is_empty())
    .then(|| format!("{}:{port}:{REDACTED}", parts[0]))
}

/// Replaces non-RFC1918, non-loopback, non-link-local IPv4 addresses with `<ip>`.
/// Preserves 3-part version numbers (`6.15.0`, `2.12.5`), `v1.2.3.4`, and `1.2.3.4.5`,
/// while redacting sentence-final `203.0.113.45.` to `<ip>.`.
pub(super) fn redact_public_ipv4(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit()
            && prev_allows_ip(line, i)
            && let Some((end, ip)) = parse_ipv4_at(line, i)
            && next_allows_ip(line, end)
        {
            if should_redact_ip(IpAddr::V4(ip)) {
                out.push_str(REDACTED_IP);
            } else {
                out.push_str(&line[i..end]);
            }
            i = end;
            continue;
        }
        let ch = line[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Replaces public IPv6 addresses with `<ip>`, preserving loopback (`::1`),
/// unspecified (`::`), ULA (`fc00::/7`), and link-local (`fe80::/10`).
/// Strips trailing `.` or a single trailing `:` so `2001:4860::8888: err`
/// redacts cleanly to `<ip>: err`.
pub(super) fn redact_public_ipv6(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if (b.is_ascii_hexdigit() || b == b':') && prev_allows_ip(line, i) {
            let mut end = i;
            while end < bytes.len()
                && (bytes[end].is_ascii_hexdigit() || bytes[end] == b':' || bytes[end] == b'.')
            {
                end += 1;
            }
            let trimmed_end = trim_ipv6_trailing(line, i, end);
            let cand = &line[i..trimmed_end];
            if next_allows_ip(line, trimmed_end)
                && let Some((v6, ip_len)) = parse_ipv6_cand(cand)
            {
                if should_redact_ip(IpAddr::V6(v6)) {
                    out.push_str(REDACTED_IP);
                } else {
                    out.push_str(&cand[..ip_len]);
                }
                i += ip_len;
                continue;
            }
        }
        let ch = line[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn parse_ipv6_cand(cand: &str) -> Option<(Ipv6Addr, usize)> {
    let colons = cand.bytes().filter(|&c| c == b':').count();
    if colons < 2 {
        return None;
    }
    if let Ok(v6) = Ipv6Addr::from_str(cand) {
        return Some((v6, cand.len()));
    }
    if let Some((addr, port)) = cand.rsplit_once(':')
        && port.parse::<u16>().is_ok()
        && let Ok(v6) = Ipv6Addr::from_str(addr)
    {
        return Some((v6, addr.len()));
    }
    None
}

fn trim_ipv6_trailing(line: &str, start: usize, mut end: usize) -> usize {
    while end > start {
        let s = &line[start..end];
        if !(s.ends_with('.') || (s.ends_with(':') && !s.ends_with("::"))) {
            break;
        }
        end -= 1;
    }
    end
}

fn prev_allows_ip(s: &str, idx: usize) -> bool {
    s[..idx].chars().next_back().is_none_or(|c| !c.is_ascii_alphanumeric() && c != '.')
}

fn next_allows_ip(s: &str, end: usize) -> bool {
    match s[end..].chars().next() {
        None => true,
        Some('.') => s[end + 1..].chars().next().is_none_or(|c| !c.is_ascii_alphanumeric()),
        Some(next) => !next.is_ascii_alphanumeric(),
    }
}

fn parse_ipv4_at(s: &str, start: usize) -> Option<(usize, Ipv4Addr)> {
    let bytes = s.as_bytes();
    let mut pos = start;
    let mut octets = [0u8; 4];
    for (idx, slot) in octets.iter_mut().enumerate() {
        let d_start = pos;
        while pos < bytes.len() && bytes[pos].is_ascii_digit() && pos - d_start < 3 {
            pos += 1;
        }
        if pos == d_start {
            return None;
        }
        *slot = s[d_start..pos].parse::<u8>().ok()?;
        if idx < 3 {
            if pos >= bytes.len() || bytes[pos] != b'.' {
                return None;
            }
            pos += 1;
        }
    }
    Some((pos, Ipv4Addr::from(octets)))
}

/// Policy over the shared IANA IP classification table: preserve loopback,
/// private/ULA, link-local, and unspecified addresses in diagnostic logs while
/// redacting globally routable and other non-local addresses to `<ip>`.
const fn should_redact_ip(ip: IpAddr) -> bool {
    !matches!(classify_ip(ip), IpClass::Loopback | IpClass::Private | IpClass::LinkLocal | IpClass::Unspecified)
}

/// Boundary scan catching standalone `prefixes` tokens inside any wrapper
/// syntax (`OPENAI=sk-...`, `{"k":"sk-ant-..."}`, `?k=AIza...`, `/sk-...`).
pub(super) fn redact_prefixed_tokens(line: &str, prefixes: &[&str], min_len: usize) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < bytes.len() {
        let boundary = i == 0
            || line[..i]
                .chars()
                .next_back()
                .is_some_and(|c| !c.is_ascii_alphanumeric() && c != '_' && c != '-');
        if boundary && let Some(end) = match_prefixed_token(line, i, prefixes, min_len) {
            out.push_str(REDACTED);
            i = end;
            continue;
        }
        let ch = line[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Returns true if `token` matches a known secret/API key prefix, an AWS
/// `AKIA`/`ASIA` key ID, or a standalone JWT (`eyJ...` with `.` separator).
pub(super) fn is_prefixed_secret(token: &str, prefixes: &[&str], min_len: usize) -> bool {
    if token.len() < min_len {
        return false;
    }
    let lower = token.to_ascii_lowercase();
    if lower.starts_with("eyj") {
        let mut parts = token.split('.');
        return parts.next().is_some_and(|p| p.len() >= 8) && parts.next().is_some_and(|p| !p.is_empty());
    }
    if lower.starts_with("akia") || lower.starts_with("asia") {
        let all_alnum = token.bytes().all(|b| b.is_ascii_alphanumeric());
        let looks_aws = token.starts_with("AKIA")
            || token.starts_with("ASIA")
            || token.bytes().any(|b| b.is_ascii_digit());
        return all_alnum && looks_aws;
    }
    prefixes
        .iter()
        .any(|p| lower.starts_with(p) && token.len() > p.len())
}

fn match_prefixed_token(line: &str, start: usize, prefixes: &[&str], min_len: usize) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut end = start;
    while end < bytes.len()
        && (bytes[end].is_ascii_alphanumeric() || matches!(bytes[end], b'_' | b'-' | b'.' | b'/' | b':'))
    {
        end += 1;
    }
    while end > start && matches!(bytes[end - 1], b'.' | b'/' | b':') {
        end -= 1;
    }
    let token = &line[start..end];
    is_prefixed_secret(token, prefixes, min_len).then_some(end)
}

#[cfg(test)]
mod compressed_ipv6_tests {
    use super::*;

    #[test]
    fn redacts_compressed_public_ipv6_with_port_while_preserving_local() {
        let line = "pub 2001:4860::8888:10808 mapped ::ffff:203.0.113.9:443 ula fd12::1:10808 loop ::1:10808";
        assert_eq!(
            redact_public_ipv6(line),
            "pub <ip>:10808 mapped <ip>:443 ula fd12::1:10808 loop ::1:10808"
        );
    }

    #[test]
    fn redacts_windows_backslash_and_json_escaped_user_paths() {
        assert_eq!(
            redact_home_paths(r"C:\Users\Alice\AppData\Local\anclav and c:\users\bob"),
            r"C:\Users\<user>\AppData\Local\anclav and c:\users\<user>"
        );
        assert_eq!(
            redact_home_paths(r#"{"p":"C:\\Users\\Dave\\Projects","u":"\\?\C:\USERS\Carol\x"}"#),
            r#"{"p":"C:\\Users\\<user>\\Projects","u":"\\?\C:\USERS\<user>\x"}"#
        );
    }

    #[test]
    fn redacts_multiword_and_mixed_slash_windows_usernames() {
        let win_home = Some("/mnt/c/Users/Jane Doe/");
        assert_eq!(redact_home_paths_with(r"C:\Users\Jane Doe\AppData", win_home), r"C:\Users\<user>\AppData");
        assert_eq!(redact_home_paths(r"C:\\Users\\Alice\\file and C:\Users/Bob\file"), r"C:\\Users\\<user>\\file and C:\Users/<user>\file");
        let got = redact_home_paths_with(
            r#""C:\\Users\\Jane Doe\\x" /mnt/c/Users/jane doe/y "C:\Users\Jane Doe" <C:\Users\Jane Doe> <C:\Users\Alice> C:/Users\Jane Doe"#,
            win_home,
        );
        assert_eq!(got, r#""C:\\Users\\<user>\\x" /mnt/c/Users/<user>/y "C:\Users\<user>" <C:\Users\<user>> <C:\Users\<user>> C:/Users\<user>"#);
        assert_eq!(redact_home_paths_with(&got, win_home), got);
    }
}
