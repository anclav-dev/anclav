//! Hardened, strictly read-only `~/.ssh/config` host discovery for Settings → Servers.
//!
//! Opens config files with `O_NOFOLLOW | O_NONBLOCK`, enforces per-file size and
//! total file caps, guards `Include` cycles with canonical paths confined to
//! `~/.ssh/`, never reads `IdentityFile` or private keys, and skips Anclav's own
//! managed SSH entries (`anclav-*`, `enclave-*`, and the managed `ssh_config` file).

#[path = "ssh_discover_parse.rs"]
mod parse;

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use anclav_app::{AdapterError, DiscoveredSshHost, SshConfigDiscoverer};
use rustix::fs::{Mode, OFlags, open as open_fd};

use crate::layout::Layout;

use parse::{HostSection, apply_directive, push_section, resolve_hosts, tokenize_line, wildcard_match};

/// Maximum bytes read from any single SSH config file (256 KiB).
pub const MAX_CONFIG_FILE_BYTES: usize = 256 * 1024;
/// Maximum total SSH config files parsed per discovery call.
pub const MAX_CONFIG_FILES: usize = 32;
/// Defense-in-depth recursion limit for nested `Include` directives.
const MAX_INCLUDE_DEPTH: usize = 8;
const MANAGED_HEADER_PREFIXES: &[&str] = &[
    "# Written by anclav",
    "# Written by Anclav",
    "# Written by Enclave",
];

/// Local filesystem adapter discovering remote hosts from `~/.ssh/config`.
#[derive(Debug, Clone)]
pub struct FsSshConfigDiscoverer {
    user_home: Option<PathBuf>,
    skip_files: Vec<PathBuf>,
}

impl FsSshConfigDiscoverer {
    /// Builds a discoverer for the current user's home and skips Anclav's own managed `ssh_config`.
    #[must_use]
    pub fn for_layout(layout: &Layout) -> Self {
        let mut skip_files = vec![layout.ssh_entries()];
        let default_entries = Layout::platform_default().ssh_entries();
        if !skip_files.contains(&default_entries) {
            skip_files.push(default_entries);
        }
        Self {
            user_home: Layout::user_home().ok(),
            skip_files,
        }
    }

    /// Builds a discoverer pinned to an explicit home directory (primarily for tests).
    #[must_use]
    pub fn new(user_home: impl Into<PathBuf>, skip_files: Vec<PathBuf>) -> Self {
        Self {
            user_home: Some(user_home.into()),
            skip_files,
        }
    }
}

impl SshConfigDiscoverer for FsSshConfigDiscoverer {
    fn discover(&self) -> Result<Vec<DiscoveredSshHost>, AdapterError> {
        let Some(home) = &self.user_home else {
            return Ok(Vec::new());
        };
        Ok(discover_ssh_hosts(home, &self.skip_files))
    }
}

/// Discovers candidate remote SSH hosts from `<user_home>/.ssh/config` and its
/// `Include` directives under `<user_home>/.ssh/`.
#[must_use]
pub fn discover_ssh_hosts(user_home: &Path, skip_files: &[PathBuf]) -> Vec<DiscoveredSshHost> {
    let ssh_dir = user_home.join(".ssh");
    let Ok(canonical_ssh_dir) = ssh_dir.canonicalize() else {
        return Vec::new();
    };
    if !canonical_ssh_dir.is_dir() {
        return Vec::new();
    }
    let skip_set = build_skip_set(skip_files);
    let mut ctx = ParseContext {
        user_home,
        ssh_dir: &ssh_dir,
        canonical_ssh_dir: &canonical_ssh_dir,
        skip_set: &skip_set,
        visited: HashSet::new(),
        visited_inodes: HashSet::new(),
        files_read: 0,
        sections: Vec::new(),
    };
    parse_file(&ssh_dir.join("config"), 0, &[], &mut ctx);
    resolve_hosts(&ctx.sections)
}

struct ParseContext<'a> {
    user_home: &'a Path,
    ssh_dir: &'a Path,
    canonical_ssh_dir: &'a Path,
    skip_set: &'a HashSet<PathBuf>,
    visited: HashSet<PathBuf>,
    visited_inodes: HashSet<(u64, u64)>,
    files_read: usize,
    sections: Vec<HostSection>,
}

fn build_skip_set(skip_files: &[PathBuf]) -> HashSet<PathBuf> {
    let mut out = HashSet::new();
    for path in skip_files {
        out.insert(path.clone());
        if let Ok(canon) = path.canonicalize() {
            out.insert(canon);
        }
    }
    out
}

fn parse_file(path: &Path, depth: usize, guards: &[Vec<String>], ctx: &mut ParseContext<'_>) {
    if depth > MAX_INCLUDE_DEPTH
        || ctx.files_read >= MAX_CONFIG_FILES
        || ctx.skip_set.contains(path)
        || ctx.visited.contains(path)
    {
        return;
    }
    let Some((file, inode)) = open_regular_file_bounded(path) else {
        return;
    };
    let Ok(canonical) = path.canonicalize() else {
        return;
    };
    if !canonical.starts_with(ctx.canonical_ssh_dir)
        || ctx.skip_set.contains(&canonical)
        || !ctx.visited.insert(canonical)
        || !ctx.visited_inodes.insert(inode)
    {
        return;
    }
    ctx.files_read += 1;
    let Some(text) = read_opened_file_bounded(file) else {
        return;
    };
    if text.lines().next().is_some_and(|line| {
        let trimmed = line.trim_start();
        MANAGED_HEADER_PREFIXES
            .iter()
            .any(|prefix| trimmed.starts_with(prefix))
    }) {
        return;
    }

    let mut current = HostSection::scoped(guards);
    for raw_line in text.lines() {
        let tokens = tokenize_line(raw_line);
        let Some((keyword, args)) = tokens.split_first() else {
            continue;
        };
        if keyword.eq_ignore_ascii_case("host") {
            push_section(&mut ctx.sections, current);
            current = HostSection::host(guards, args.to_vec());
        } else if keyword.eq_ignore_ascii_case("match") {
            push_section(&mut ctx.sections, current);
            current = HostSection::match_block();
        } else if keyword.eq_ignore_ascii_case("include") {
            if current.is_match {
                continue;
            }
            let resume_patterns = current.patterns.clone();
            let mut next_guards = guards.to_vec();
            if !current.is_unconditional() && !resume_patterns.is_empty() {
                next_guards.push(resume_patterns.clone());
            }
            push_section(&mut ctx.sections, current);
            'include: for pattern in args {
                if ctx.files_read >= MAX_CONFIG_FILES {
                    break 'include;
                }
                for target in
                    resolve_include_targets(pattern, ctx.user_home, ctx.ssh_dir, ctx.canonical_ssh_dir)
                {
                    if ctx.files_read >= MAX_CONFIG_FILES {
                        break 'include;
                    }
                    parse_file(&target, depth + 1, &next_guards, ctx);
                }
            }
            current = HostSection::host(guards, resume_patterns);
        } else if !current.is_match {
            apply_directive(&mut current, keyword, args);
        }
    }
    push_section(&mut ctx.sections, current);
}

fn open_regular_file_bounded(path: &Path) -> Option<(File, (u64, u64))> {
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let fd = open_fd(path, flags, Mode::empty()).ok()?;
    let file = File::from(fd);
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX_CONFIG_FILE_BYTES as u64 {
        return None;
    }
    Some((file, (meta.dev(), meta.ino())))
}

fn read_opened_file_bounded(file: File) -> Option<String> {
    let mut buf = Vec::new();
    let limit = (MAX_CONFIG_FILE_BYTES + 1) as u64;
    file.take(limit).read_to_end(&mut buf).ok()?;
    if buf.len() > MAX_CONFIG_FILE_BYTES {
        return None;
    }
    Some(String::from_utf8_lossy(&buf).into_owned())
}

/// Safely opens `path` without following symlinks or blocking on special files,
/// verifies it is a regular file, and reads at most `MAX_CONFIG_FILE_BYTES`.
#[cfg(test)]
pub(crate) fn read_regular_file_bounded(path: &Path) -> Option<String> {
    let (file, _) = open_regular_file_bounded(path)?;
    read_opened_file_bounded(file)
}

fn resolve_include_targets(
    raw: &str,
    user_home: &Path,
    ssh_dir: &Path,
    canonical_ssh_dir: &Path,
) -> Vec<PathBuf> {
    if raw.is_empty() || raw.chars().any(|c| c == '\0' || c.is_control()) {
        return Vec::new();
    }
    let expanded = if let Some(rest) = raw.strip_prefix("~/") {
        user_home.join(rest)
    } else if raw == "~" {
        return Vec::new();
    } else {
        let p = Path::new(raw);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            ssh_dir.join(p)
        }
    };
    let Some(file_pat) = expanded.file_name().and_then(OsStr::to_str) else {
        return Vec::new();
    };
    let parent = expanded.parent().unwrap_or(ssh_dir);
    if parent.to_str().is_none_or(|p| p.contains('*') || p.contains('?')) {
        return Vec::new();
    }
    let Ok(canonical_parent) = parent.canonicalize() else {
        return Vec::new();
    };
    if !canonical_parent.starts_with(canonical_ssh_dir) || !canonical_parent.is_dir() {
        return Vec::new();
    }
    if file_pat.contains('*') || file_pat.contains('?') {
        let Ok(entries) = fs::read_dir(&canonical_parent) else {
            return Vec::new();
        };
        let mut matched: Vec<PathBuf> = entries
            .filter_map(io::Result::ok)
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                if name.starts_with('.') && !file_pat.starts_with('.') {
                    return None;
                }
                wildcard_match(file_pat, &name).then(|| canonical_parent.join(name))
            })
            .collect();
        matched.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
        matched
    } else {
        vec![canonical_parent.join(file_pat)]
    }
}

#[cfg(test)]
#[path = "ssh_discover_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "ssh_discover_edge_tests.rs"]
mod edge_tests;
