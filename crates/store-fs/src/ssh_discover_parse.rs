//! Pure OpenSSH config line tokenization, section matching, and host resolution
//! for `ssh_discover.rs`.

use std::collections::HashSet;
use std::net::IpAddr;

use anclav_app::DiscoveredSshHost;
use anclav_domain::{SSH_PORT, ServerHost, ServerName, ServerUser};

const DEFAULT_SSH_PORT: u16 = SSH_PORT.get();
const SKIP_ALIAS_PREFIXES: &[&str] = &["anclav-", "enclave-"];
/// Cap for expanded `HostName` output (above `ServerHost`'s 253-byte max) so
/// pathological `%h%h...` templates cannot allocate unbounded memory.
pub(super) const MAX_EXPANDED_HOST_BYTES: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ParsedPort {
    Unset,
    Valid(u16),
    Invalid,
}

#[derive(Debug, Clone)]
pub(super) struct HostSection {
    pub(super) guards: Vec<Vec<String>>,
    pub(super) patterns: Vec<String>,
    pub(super) is_match: bool,
    pub(super) hostname: Option<String>,
    pub(super) user: Option<String>,
    pub(super) port: ParsedPort,
}

impl HostSection {
    pub(super) fn scoped(guards: &[Vec<String>]) -> Self {
        Self::host(guards, vec!["*".to_owned()])
    }

    pub(super) fn host(guards: &[Vec<String>], patterns: Vec<String>) -> Self {
        let patterns = patterns
            .into_iter()
            .map(|p| strip_control_and_bidi(&p))
            .filter(|p| !p.is_empty())
            .collect();
        Self {
            guards: guards.to_vec(),
            patterns,
            is_match: false,
            hostname: None,
            user: None,
            port: ParsedPort::Unset,
        }
    }

    pub(super) const fn match_block() -> Self {
        Self {
            guards: Vec::new(),
            patterns: Vec::new(),
            is_match: true,
            hostname: None,
            user: None,
            port: ParsedPort::Unset,
        }
    }

    pub(super) const fn has_options(&self) -> bool {
        self.hostname.is_some() || self.user.is_some() || !matches!(self.port, ParsedPort::Unset)
    }

    pub(super) fn is_unconditional(&self) -> bool {
        self.patterns.len() == 1 && self.patterns[0] == "*"
    }
}

pub(super) fn push_section(sections: &mut Vec<HostSection>, section: HostSection) {
    if !section.is_match && (!section.patterns.is_empty() || section.has_options()) {
        sections.push(section);
    }
}

pub(super) fn apply_directive(section: &mut HostSection, keyword: &str, args: &[String]) {
    let Some(val) = args.first() else {
        return;
    };
    if keyword.eq_ignore_ascii_case("hostname") {
        if section.hostname.is_none() {
            section.hostname = Some(val.clone());
        }
    } else if keyword.eq_ignore_ascii_case("user") {
        if section.user.is_none() {
            section.user = Some(val.clone());
        }
    } else if keyword.eq_ignore_ascii_case("port") && matches!(section.port, ParsedPort::Unset) {
        section.port = match val.parse::<u16>() {
            Ok(port) if port > 0 => ParsedPort::Valid(port),
            _ => ParsedPort::Invalid,
        };
    }
}

pub(super) fn resolve_hosts(sections: &[HostSection]) -> Vec<DiscoveredSshHost> {
    let mut seen_aliases = HashSet::new();
    let mut candidates = Vec::new();
    for section in sections {
        for pat in &section.patterns {
            if !is_concrete_alias(pat) {
                continue;
            }
            let alias = strip_control_and_bidi(pat);
            if alias.is_empty()
                || is_skipped_alias(&alias)
                || is_loopback_or_local(&alias)
                || !section_matches_all(section, &alias)
            {
                continue;
            }
            if ServerName::try_from(alias.as_str()).is_err() {
                continue;
            }
            if seen_aliases.insert(alias.to_ascii_lowercase()) {
                candidates.push(alias);
            }
        }
    }

    let mut out = Vec::new();
    for alias in candidates {
        let mut hostname: Option<String> = None;
        let mut user: Option<String> = None;
        let mut port = ParsedPort::Unset;

        for section in sections {
            if !section_matches_all(section, &alias) {
                continue;
            }
            if hostname.is_none()
                && let Some(h) = &section.hostname
            {
                hostname = Some(h.clone());
            }
            if user.is_none()
                && let Some(u) = &section.user
            {
                user = Some(u.clone());
            }
            if matches!(port, ParsedPort::Unset) && !matches!(section.port, ParsedPort::Unset) {
                port = section.port;
            }
        }

        let raw_host = hostname.as_deref().unwrap_or(&alias);
        let expanded = expand_hostname_tokens(raw_host, &alias);
        let sanitized_host = strip_ipv6_brackets(&strip_control_and_bidi(&expanded));
        if is_loopback_or_local(&sanitized_host) || ServerHost::try_from(sanitized_host.as_str()).is_err() {
            continue;
        }
        let resolved_port = match port {
            ParsedPort::Valid(p) => p,
            ParsedPort::Unset | ParsedPort::Invalid => DEFAULT_SSH_PORT,
        };
        let resolved_user = user
            .map(|u| strip_control_and_bidi(&u))
            .filter(|u| ServerUser::try_from(u.as_str()).is_ok());

        out.push(DiscoveredSshHost {
            alias,
            host: sanitized_host,
            port: resolved_port,
            user: resolved_user,
        });
    }
    out
}

fn is_concrete_alias(pattern: &str) -> bool {
    !pattern.is_empty() && !pattern.contains(['*', '?', '[', ']', '!', '%'])
}

fn is_skipped_alias(alias: &str) -> bool {
    let lower = alias.to_ascii_lowercase();
    SKIP_ALIAS_PREFIXES.iter().any(|prefix| lower.starts_with(prefix))
}

fn is_loopback_or_local(host: &str) -> bool {
    let lower = host.to_ascii_lowercase();
    let trimmed = lower.trim_end_matches('.');
    if trimmed == "localhost" || trimmed.ends_with(".localhost") || trimmed == "localhost.localdomain" {
        return true;
    }
    lower.parse::<IpAddr>().is_ok_and(|ip| {
        let canonical = ip.to_canonical();
        canonical.is_loopback() || canonical.is_unspecified()
    })
}

pub(super) fn expand_hostname_tokens(raw: &str, alias: &str) -> String {
    if !raw.contains('%') {
        return raw.to_owned();
    }
    let mut out = String::with_capacity(raw.len().min(MAX_EXPANDED_HOST_BYTES));
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c == '%' {
            match chars.next() {
                Some('h') => out.push_str(alias),
                Some('%') | None => out.push('%'),
                Some(other) => {
                    out.push('%');
                    out.push(other);
                }
            }
        } else {
            out.push(c);
        }
        if out.len() > MAX_EXPANDED_HOST_BYTES {
            break;
        }
    }
    out
}

fn strip_ipv6_brackets(host: &str) -> String {
    host.strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(host)
        .to_owned()
}

fn strip_control_and_bidi(s: &str) -> String {
    s.chars()
        .filter(|&c| {
            !c.is_control()
                && !matches!(
                    c,
                    '\u{061C}'
                        | '\u{200E}'
                        | '\u{200F}'
                        | '\u{202A}'..='\u{202E}'
                        | '\u{2066}'..='\u{2069}'
                        | '\u{FEFF}'
                )
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

fn section_matches_all(section: &HostSection, alias: &str) -> bool {
    section.guards.iter().all(|guard| section_matches(guard, alias))
        && section_matches(&section.patterns, alias)
}

fn section_matches(patterns: &[String], alias: &str) -> bool {
    let mut matched_positive = false;
    for pat in patterns {
        if let Some(neg) = pat.strip_prefix('!') {
            if wildcard_match(neg, alias) {
                return false;
            }
        } else if wildcard_match(pat, alias) {
            matched_positive = true;
        }
    }
    matched_positive
}

pub(super) fn wildcard_match(pattern: &str, text: &str) -> bool {
    let pat_chars: Vec<char> = pattern.chars().collect();
    let text_chars: Vec<char> = text.chars().collect();
    let (mut pat_idx, mut text_idx) = (0usize, 0usize);
    let mut star_pat: Option<usize> = None;
    let mut star_text = 0usize;

    while text_idx < text_chars.len() {
        if pat_idx < pat_chars.len()
            && (pat_chars[pat_idx] == '?' || pat_chars[pat_idx] == text_chars[text_idx])
        {
            pat_idx += 1;
            text_idx += 1;
        } else if pat_idx < pat_chars.len() && pat_chars[pat_idx] == '*' {
            star_pat = Some(pat_idx);
            star_text = text_idx;
            pat_idx += 1;
        } else if let Some(saved_pat) = star_pat {
            pat_idx = saved_pat + 1;
            star_text += 1;
            text_idx = star_text;
        } else {
            return false;
        }
    }
    while pat_idx < pat_chars.len() && pat_chars[pat_idx] == '*' {
        pat_idx += 1;
    }
    pat_idx == pat_chars.len()
}

pub(super) fn tokenize_line(line: &str) -> Vec<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return Vec::new();
    }
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut saw_key_sep = false;

    for ch in trimmed.chars() {
        if in_quotes {
            if ch == '"' {
                in_quotes = false;
            } else {
                cur.push(ch);
            }
        } else if ch == '"' {
            in_quotes = true;
        } else if ch == '#' && cur.is_empty() {
            break;
        } else if ch == '=' && !saw_key_sep && (tokens.is_empty() || (tokens.len() == 1 && cur.is_empty())) {
            if !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
            saw_key_sep = true;
        } else if ch.is_whitespace() {
            if !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}
