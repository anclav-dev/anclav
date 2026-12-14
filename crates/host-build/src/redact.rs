//! Streaming and line-level privacy redactor for host build output ([ADR 0030]).
//!
//! Before any stdout/stderr crosses `vsock:7003` back to the guest VM, this
//! redactor scrubs real host paths (case-insensitively, including `/private/var`
//! and `%20` percent-encoded aliases), scratch/work roots, computer hostname,
//! and username — ordering replacements longest-first so shorter prefixes never
//! leave fragments behind.

use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

/// Neutral guest path prefix for the synced project workspace.
const GUEST_WORK_PREFIX: &str = "/work";
/// Neutral guest home directory replacement.
const GUEST_HOME: &str = "/home/user";
/// Neutral guest temp directory replacement.
const GUEST_TMP: &str = "/tmp";
/// Neutral guest build scratch directory replacement.
const GUEST_BUILD_ROOT: &str = "/tmp/build";
/// Neutral guest username replacement.
const GUEST_USER: &str = "user";
/// Neutral guest hostname replacement.
const GUEST_HOSTNAME: &str = "workstation";
/// Minimum length for replacing a stripped `.local` short hostname.
const MIN_SHORT_HOSTNAME_LEN: usize = 3;
/// Minimum length for standalone word-bounded username redaction; shorter usernames
/// use path rules plus contextual patterns (`<user>@`, `user=<user>`) to avoid
/// mangling common source identifiers.
const MIN_STANDALONE_USERNAME_LEN: usize = 4;
/// Maximum byte length buffered per line in [`LogRedactor::redact_stream`].
const MAX_STREAM_LINE_BYTES: usize = 64 * 1024;

/// Inputs describing real host identifiers to scrub from build logs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedactConfig {
    /// Guest-facing project name (used in `/work/<project_name>`).
    pub project_name: String,
    /// Real host project directory path.
    pub host_project_dir: PathBuf,
    /// Ephemeral copy-on-write snapshot directory path, if active.
    pub snapshot_dir: Option<PathBuf>,
    /// Ephemeral scratch `HOME` directory path, if active.
    pub scratch_home: Option<PathBuf>,
    /// Ephemeral scratch `TMPDIR` directory path, if active.
    pub scratch_tmp: Option<PathBuf>,
    /// Ephemeral per-build `work_root` directory path, if active.
    pub work_root: Option<PathBuf>,
    /// Host `scratch_root` parent directory path, if active.
    pub scratch_root: Option<PathBuf>,
    /// Real host user home directory path.
    pub host_home: PathBuf,
    /// Real host username.
    pub host_username: String,
    /// Real host computer name (e.g. `My-MacBook-Pro.local`).
    pub host_hostname: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PathRule {
    needle: String,
    needle_lower: String,
    replacement: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TokenRule {
    needle: String,
    replacement: String,
    require_word_boundaries: bool,
}

/// Scrubs host-identifying paths, usernames, and hostnames from build output.
#[derive(Debug, Clone)]
pub struct LogRedactor {
    path_rules: Vec<PathRule>,
    token_rules: Vec<TokenRule>,
}

impl LogRedactor {
    /// Builds a redactor with all rules ordered longest-first.
    pub fn new(cfg: &RedactConfig) -> Self {
        let guest_project = format!("{GUEST_WORK_PREFIX}/{}", cfg.project_name);

        let mut path_rules = Vec::new();
        if let Some(ref snap) = cfg.snapshot_dir {
            push_path_variants(&mut path_rules, snap, &guest_project);
        }
        push_path_variants(&mut path_rules, &cfg.host_project_dir, &guest_project);
        if let Some(ref shome) = cfg.scratch_home {
            push_path_variants(&mut path_rules, shome, GUEST_HOME);
        }
        if let Some(ref stmp) = cfg.scratch_tmp {
            push_path_variants(&mut path_rules, stmp, GUEST_TMP);
        }
        if let Some(ref wroot) = cfg.work_root {
            push_path_variants(&mut path_rules, wroot, GUEST_BUILD_ROOT);
        }
        if let Some(ref sroot) = cfg.scratch_root {
            push_path_variants(&mut path_rules, sroot, GUEST_BUILD_ROOT);
        }
        push_path_variants(&mut path_rules, &cfg.host_home, GUEST_HOME);

        // Sort longest-first so prefixes (e.g. `/Users/alice`) never win over
        // longer paths (e.g. `/Users/alice/Code/my-app`).
        path_rules.sort_by(|a, b| {
            b.needle
                .len()
                .cmp(&a.needle.len())
                .then_with(|| a.needle_lower.cmp(&b.needle_lower))
        });
        path_rules.dedup_by(|a, b| a.needle_lower == b.needle_lower);

        let mut token_rules = Vec::new();
        add_hostname_rules(&mut token_rules, &cfg.host_hostname);
        add_username_rules(&mut token_rules, &cfg.host_username);
        token_rules.sort_by(|a, b| b.needle.len().cmp(&a.needle.len()));

        Self {
            path_rules,
            token_rules,
        }
    }

    /// Redacts a single log line (preserving any trailing newline).
    pub fn redact_line(&self, line: &str) -> String {
        let mut current = line.to_owned();
        for rule in &self.path_rules {
            current = replace_ascii_case_insensitive(&current, &rule.needle_lower, &rule.replacement);
        }
        for rule in &self.token_rules {
            if rule.require_word_boundaries {
                current = replace_word_bounded_ci(&current, &rule.needle, &rule.replacement);
            } else {
                current = replace_ascii_case_insensitive(
                    &current,
                    &rule.needle.to_ascii_lowercase(),
                    &rule.replacement,
                );
            }
        }
        current
    }

    /// Redacts a multi-line string buffer.
    pub fn redact_text(&self, text: &str) -> String {
        self.redact_line(text)
    }

    /// Redacts captured raw output bytes, dropping any incomplete trailing line
    /// when `truncated` is `true` so a split host path/username cannot leak.
    pub fn redact_captured_output(&self, raw: &[u8], truncated: bool) -> String {
        let slice = if truncated {
            match raw.iter().rposition(|&b| b == b'\n') {
                Some(idx) => &raw[..=idx],
                None => &[],
            }
        } else {
            raw
        };
        let lossy = String::from_utf8_lossy(slice);
        self.redact_text(&lossy)
    }

    /// Streams lines from `reader` with bounded per-line memory and lossy UTF-8 decoding.
    pub fn redact_stream<R: BufRead, W: Write>(&self, mut reader: R, writer: &mut W) -> io::Result<()> {
        let mut buf = Vec::new();
        loop {
            buf.clear();
            let read = read_bounded_line(&mut reader, &mut buf, MAX_STREAM_LINE_BYTES)?;
            if read == 0 {
                break;
            }
            let lossy = String::from_utf8_lossy(&buf);
            let scrubbed = self.redact_line(&lossy);
            writer.write_all(scrubbed.as_bytes())?;
        }
        Ok(())
    }
}

fn read_bounded_line<R: BufRead>(reader: &mut R, out: &mut Vec<u8>, limit: usize) -> io::Result<usize> {
    let mut total = 0;
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            return Ok(total);
        }
        let remaining = limit.saturating_sub(total);
        if remaining == 0 {
            return Ok(total);
        }
        let newline_pos = available.iter().position(|&b| b == b'\n');
        let take = match newline_pos {
            Some(pos) => (pos + 1).min(remaining),
            None => available.len().min(remaining),
        };
        out.extend_from_slice(&available[..take]);
        reader.consume(take);
        total += take;
        if newline_pos.is_some_and(|pos| pos < take) || total >= limit {
            return Ok(total);
        }
    }
}

fn add_hostname_rules(out: &mut Vec<TokenRule>, host_hostname: &str) {
    let host_trimmed = host_hostname.trim();
    if host_trimmed.is_empty() || host_trimmed.eq_ignore_ascii_case(GUEST_HOSTNAME) {
        return;
    }
    out.push(TokenRule {
        needle: host_trimmed.to_owned(),
        replacement: GUEST_HOSTNAME.to_owned(),
        require_word_boundaries: true,
    });
    let lower = host_trimmed.to_ascii_lowercase();
    if let Some(short_len) = lower.strip_suffix(".local").map(str::len)
        && short_len >= MIN_SHORT_HOSTNAME_LEN
    {
        let short = &host_trimmed[..short_len];
        if !short.eq_ignore_ascii_case(GUEST_HOSTNAME) {
            out.push(TokenRule {
                needle: short.to_owned(),
                replacement: GUEST_HOSTNAME.to_owned(),
                require_word_boundaries: true,
            });
        }
    }
}

fn add_username_rules(out: &mut Vec<TokenRule>, host_username: &str) {
    let user_trimmed = host_username.trim();
    if user_trimmed.is_empty() || user_trimmed.eq_ignore_ascii_case(GUEST_USER) {
        return;
    }
    if user_trimmed.len() >= MIN_STANDALONE_USERNAME_LEN {
        out.push(TokenRule {
            needle: user_trimmed.to_owned(),
            replacement: GUEST_USER.to_owned(),
            require_word_boundaries: true,
        });
    } else {
        // Short usernames (< 4 chars) only match in unambiguous user-context forms
        // so normal source identifiers are not corrupted.
        out.push(TokenRule {
            needle: format!("{user_trimmed}@"),
            replacement: format!("{GUEST_USER}@"),
            require_word_boundaries: false,
        });
        out.push(TokenRule {
            needle: format!("user={user_trimmed}"),
            replacement: format!("user={GUEST_USER}"),
            require_word_boundaries: true,
        });
    }
}

fn push_path_variants(out: &mut Vec<PathRule>, path: &Path, replacement: &str) {
    let Some(raw) = path.to_str() else {
        return;
    };
    let trimmed = raw.trim_end_matches('/');
    if trimmed.is_empty() || trimmed == "/" {
        return;
    }

    let mut base_forms = vec![trimmed.to_owned()];
    if let Some(rest) = trimmed.strip_prefix("/private")
        && (rest.starts_with("/var/") || rest.starts_with("/tmp/") || rest == "/var" || rest == "/tmp")
    {
        base_forms.push(rest.to_owned());
    } else if trimmed.starts_with("/var/") || trimmed.starts_with("/tmp/") {
        base_forms.push(format!("/private{trimmed}"));
    }

    for form in base_forms {
        push_single_rule(out, &form, replacement);
        if form.contains(' ') {
            push_single_rule(out, &form.replace(' ', "%20"), replacement);
        }
    }
}

fn push_single_rule(out: &mut Vec<PathRule>, needle: &str, replacement: &str) {
    out.push(PathRule {
        needle: needle.to_owned(),
        needle_lower: needle.to_ascii_lowercase(),
        replacement: replacement.to_owned(),
    });
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn replace_ascii_case_insensitive(haystack: &str, needle_lower: &str, replacement: &str) -> String {
    if needle_lower.is_empty() || haystack.len() < needle_lower.len() {
        return haystack.to_owned();
    }
    let hay_lower = haystack.to_ascii_lowercase();
    if !hay_lower.contains(needle_lower) {
        return haystack.to_owned();
    }

    let mut out = String::with_capacity(haystack.len());
    let mut cursor = 0;
    while let Some(rel) = hay_lower[cursor..].find(needle_lower) {
        let start = cursor + rel;
        let end = start + needle_lower.len();
        out.push_str(&haystack[cursor..start]);
        out.push_str(replacement);
        cursor = end;
    }
    out.push_str(&haystack[cursor..]);
    out
}

fn replace_word_bounded_ci(haystack: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() || haystack.len() < needle.len() {
        return haystack.to_owned();
    }

    // `to_ascii_lowercase` preserves byte offsets and UTF-8 char boundaries.
    let search_haystack = haystack.to_ascii_lowercase();
    let search_needle = needle.to_ascii_lowercase();

    let bytes = haystack.as_bytes();
    let mut out = String::with_capacity(haystack.len());
    let mut cursor = 0;

    while let Some(rel) = search_haystack[cursor..].find(&search_needle) {
        let start = cursor + rel;
        let end = start + search_needle.len();

        let prev_ok = start == 0 || !is_word_byte(bytes[start - 1]);
        let next_ok = end == bytes.len() || !is_word_byte(bytes[end]);

        if prev_ok && next_ok {
            out.push_str(&haystack[cursor..start]);
            out.push_str(replacement);
            cursor = end;
        } else {
            let next_char_len = haystack[start..].chars().next().map_or(1, char::len_utf8);
            let step = start + next_char_len;
            out.push_str(&haystack[cursor..step]);
            cursor = step;
        }
    }

    out.push_str(&haystack[cursor..]);
    out
}

#[cfg(test)]
#[path = "redact_tests.rs"]
mod tests;
