//! ssh `Host` entries for agent apps: one file of entries in the data directory,
//! rewritten when profiles change, and one `Include` line for it at the top of the
//! person's ssh config, added only when they ask and removed the same way.

use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anclav_domain::ProfileId;

use crate::Result;
use crate::login::{Login, config_path};

/// Marks our line, so removing it never touches the person's own.
const MARKER: &str = "# anclav: profiles as ssh hosts (Settings → Integrations)";
const PREVIOUS_MARKERS: &[&str] = &[
    "# Anclav: profiles as ssh hosts (Settings → Integrations)",
    "# Anclav: profiles as ssh hosts (Settings → SSH for agent apps)",
];
const LEGACY_MARKER_PREFIXES: &[&str] = &[
    "# Anclav: profiles as ssh hosts",
    "# Enclave: profiles as ssh hosts",
];
const LEGACY_INCLUDE_SUFFIXES: &[&str] = &["/Enclave/ssh_config"];
const ENTRIES_HEADER: &str = "# Written by anclav and rewritten when profiles change; edits here are lost.\n";
const PRIVATE_DIR: u32 = 0o700;
const PRIVATE_FILE: u32 = 0o600;
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// The SSH `Host` alias for a profile (`anclav-<id>`): single source of truth
/// shared between the generated `ssh_config` and the desktop UI.
pub fn ssh_alias(id: &ProfileId) -> String {
    format!("anclav-{id}")
}

/// The file of `Host` entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostEntries {
    pub path: PathBuf,
}

impl HostEntries {
    /// The name agent apps reach a profile by (`ssh anclav-<id>`): prefixed, so it
    /// never shadows a host of the person's own.
    pub fn alias(id: &ProfileId) -> String {
        ssh_alias(id)
    }

    pub fn render(logins: &[(ProfileId, Login)]) -> Result<String> {
        let mut out = ENTRIES_HEADER.to_owned();
        for (id, login) in logins {
            out.push('\n');
            out.push_str(&login.host_block(&Self::alias(id))?);
        }
        Ok(out)
    }

    /// Writes the entries; the same entries are not written again (the data
    /// directory is watched: a write is a change). Refuses symlinks at the
    /// Anclav-owned entries path (unlike `~/.ssh/config`, which a user may
    /// symlink from a dotfiles repo).
    pub fn write(&self, logins: &[(ProfileId, Login)]) -> Result<()> {
        if let Ok(meta) = fs::symlink_metadata(&self.path)
            && meta.file_type().is_symlink()
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("refusing to write symlink {}", self.path.display()),
            )
            .into());
        }
        let text = Self::render(logins)?;
        if fs::read_to_string(&self.path).is_ok_and(|now| now == text) {
            return Ok(());
        }
        write_private(&self.path, &text)
    }

    /// The programs the entries' `ProxyCommand`s run (absent file: none), so a
    /// caller can tell whether they still name a path that works.
    pub fn proxy_programs(&self) -> io::Result<Vec<PathBuf>> {
        let text = match fs::read_to_string(&self.path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            other => other?,
        };
        Ok(text
            .lines()
            .filter_map(|l| l.trim_start().strip_prefix("ProxyCommand "))
            .filter_map(first_shell_word)
            .map(|w| PathBuf::from(w.replace("%%", "%")))
            .collect())
    }

    pub fn remove(&self) -> io::Result<()> {
        match fs::remove_file(&self.path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

/// The first word of `line` as the shell reads it, for the words
/// `login::shell_quote` writes: plain, or single-quoted with `'\''` inside.
fn first_shell_word(line: &str) -> Option<String> {
    let line = line.trim_start();
    let Some(mut rest) = line.strip_prefix('\'') else {
        return line.split_whitespace().next().map(str::to_owned);
    };
    let mut word = String::new();
    loop {
        let end = rest.find('\'')?;
        word.push_str(&rest[..end]);
        rest = &rest[end + 1..];
        match rest.strip_prefix("\\''") {
            Some(after) => {
                word.push('\'');
                rest = after;
            }
            None => return Some(word),
        }
    }
}

/// The person's ssh config and the line that includes our entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncludeLine {
    /// Usually `~/.ssh/config`.
    pub config: PathBuf,
    line: String,
}

impl IncludeLine {
    /// The person's ssh config, `~/.ssh/config`.
    pub fn user_config() -> PathBuf {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        home.join(".ssh/config")
    }

    pub fn new(config: PathBuf, entries: &HostEntries) -> Result<Self> {
        Ok(Self {
            config,
            line: format!("Include {}", config_path(&entries.path)?),
        })
    }

    /// The line as it goes into the config.
    pub fn line(&self) -> &str {
        &self.line
    }

    /// At the top: ssh takes the first value it finds for an option, and an
    /// `Include` below a `Host` line would belong to that host only. Strips
    /// any legacy `# Enclave:` include blocks first.
    pub fn added_to(&self, config: &str) -> String {
        let mut upgraded = config.to_owned();
        for prev in PREVIOUS_MARKERS {
            upgraded = upgraded.replace(prev, MARKER);
        }
        let cleaned = strip_matching(&upgraded, |l| is_legacy_marker(l) || is_legacy_include(l));
        if self.is_in(&cleaned) {
            return cleaned;
        }
        format!("{MARKER}\n{}\n\n{cleaned}", self.line)
    }

    pub fn removed_from(&self, config: &str) -> String {
        strip_matching(config, |l| {
            let trimmed = l.trim_end();
            trimmed == MARKER
                || PREVIOUS_MARKERS.contains(&trimmed)
                || trimmed == self.line
                || is_legacy_marker(l)
                || is_legacy_include(l)
        })
    }

    pub fn is_in(&self, config: &str) -> bool {
        config.lines().any(|l| l.trim_end() == self.line)
    }

    /// Adds the line (and cleans up legacy Enclave includes); preserves dotfiles
    /// symlinks and keeps everything else and safe permissions.
    pub fn install(&self) -> Result<()> {
        let text = read_or_empty(&self.config)?;
        let desired = self.added_to(&text);
        if desired != text {
            write_user_config(&self.config, &desired)?;
        }
        Ok(())
    }

    /// Takes our line (and any legacy Enclave includes) out again, preserving symlinks.
    pub fn uninstall(&self) -> Result<()> {
        let text = read_or_empty(&self.config)?;
        let desired = self.removed_from(&text);
        if desired != text {
            write_user_config(&self.config, &desired)?;
        }
        Ok(())
    }

    pub fn installed(&self) -> Result<bool> {
        Ok(self.is_in(&read_or_empty(&self.config)?))
    }
}

fn is_legacy_marker(line: &str) -> bool {
    let trimmed = line.trim_end();
    LEGACY_MARKER_PREFIXES
        .iter()
        .any(|prefix| trimmed.starts_with(prefix))
}

fn is_legacy_include(line: &str) -> bool {
    let trimmed = line.trim();
    let Some(rest) = trimmed
        .get(..7)
        .filter(|kw| kw.eq_ignore_ascii_case("include"))
        .and_then(|_| trimmed.get(7..))
        .filter(|r| r.starts_with([' ', '\t']))
    else {
        return false;
    };
    let path = rest.trim().trim_matches('"').trim_matches('\'');
    LEGACY_INCLUDE_SUFFIXES
        .iter()
        .any(|suffix| path.ends_with(suffix))
}

fn strip_matching(config: &str, mut matches: impl FnMut(&str) -> bool) -> String {
    let mut kept = Vec::new();
    let mut just_removed = false;
    for line in config.split_inclusive('\n') {
        if matches(line) {
            just_removed = true;
        } else if just_removed && (line == "\n" || line == "\r\n") {
            just_removed = false;
        } else {
            just_removed = false;
            kept.push(line);
        }
    }
    kept.concat()
}

fn read_or_empty(path: &Path) -> io::Result<String> {
    match fs::read_to_string(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        other => other,
    }
}

/// Ensures `dir` exists as a directory with `0o700`. When `follow_symlinks` is
/// false (Anclav-owned paths), symlinks are rejected; when true (`~/.ssh`), a
/// directory symlink is followed while rejecting broken or non-directory targets.
fn ensure_dir(dir: &Path, follow_symlinks: bool) -> io::Result<()> {
    let stat = |p: &Path| {
        if follow_symlinks {
            fs::metadata(p)
        } else {
            fs::symlink_metadata(p)
        }
    };
    let check_mode = |meta: &fs::Metadata| -> io::Result<()> {
        if !meta.file_type().is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("{} is not a regular directory", dir.display()),
            ));
        }
        if meta.permissions().mode() & 0o777 != PRIVATE_DIR {
            fs::set_permissions(dir, fs::Permissions::from_mode(PRIVATE_DIR))?;
        }
        Ok(())
    };
    match stat(dir) {
        Ok(meta) => return check_mode(&meta),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    if follow_symlinks && fs::symlink_metadata(dir).is_ok() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{} is a broken symlink", dir.display()),
        ));
    }
    fs::DirBuilder::new()
        .recursive(true)
        .mode(PRIVATE_DIR)
        .create(dir)?;
    check_mode(&stat(dir)?)
}

fn ensure_private_dir(dir: &Path) -> io::Result<()> {
    ensure_dir(dir, false)
}

fn ensure_user_dir(dir: &Path) -> io::Result<()> {
    ensure_dir(dir, true)
}

/// Atomically writes `text` to `target` (creating a `0o600` temp file beside it);
/// when `require_owner_uid` is `Some(uid)`, verifies the temp file's creating uid matches.
fn write_atomic(target: &Path, text: &str, require_owner_uid: Option<u32>) -> Result<()> {
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut tmp = target.as_os_str().to_owned();
    tmp.push(format!(".anclav-tmp.{}.{seq}", std::process::id()));
    let tmp = PathBuf::from(tmp);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(PRIVATE_FILE)
        .open(&tmp)?;
    if let Some(target_uid) = require_owner_uid
        && file.metadata()?.uid() != target_uid
    {
        drop(file);
        let _ = fs::remove_file(&tmp);
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("refusing to write {} owned by another user", target.display()),
        )
        .into());
    }
    if let Err(e) = file.write_all(text.as_bytes()) {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    drop(file);
    if let Err(e) = fs::rename(&tmp, target) {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

/// Writes the user's `~/.ssh/config`, preserving dotfiles symlinks by resolving the
/// canonical regular-file target (owned by current uid) and replacing it atomically.
fn write_user_config(path: &Path, text: &str) -> Result<()> {
    if let Some(dir) = path.parent()
        && !dir.as_os_str().is_empty()
    {
        ensure_user_dir(dir)?;
    }
    if let Ok(meta) = fs::symlink_metadata(path)
        && meta.file_type().is_symlink()
    {
        let target = fs::canonicalize(path)?;
        let target_meta = fs::symlink_metadata(&target)?;
        if !target_meta.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("{} is not a regular file", target.display()),
            )
            .into());
        }
        return write_atomic(&target, text, Some(target_meta.uid()));
    }
    write_atomic(path, text, None)
}

/// Replaces the file whole (a temporary file, then a rename), readable by the
/// person only, as ssh wants its config.
fn write_private(path: &Path, text: &str) -> Result<()> {
    if let Some(dir) = path.parent()
        && !dir.as_os_str().is_empty()
    {
        ensure_private_dir(dir)?;
    }
    write_atomic(path, text, None)
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests fail by panicking")]
#[path = "config_symlink_tests.rs"]
mod symlink_tests;
