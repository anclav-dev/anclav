//! Strictly opt-in, hardened read-only scanner for local host provider/endpoint
//! configurations (`OpenCode`, Claude, Codex, Kimi).
//!
//! Opens candidate files with `O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC`,
//! verifies `metadata().is_file()`, caps reads at 256 KiB, never touches macOS
//! Keychain or Cursor `SQLite`, never logs secrets, and sanitizes all display
//! strings against `BiDi` overrides and control characters.

#[path = "host_provider_discover_opencode.rs"]
mod opencode_db;
#[path = "host_provider_discover_parse.rs"]
mod parse;
#[path = "host_provider_discover_toml.rs"]
mod toml_parse;

use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use anclav_app::{AdapterError, HostProviderDiscoverer, ResolvedHostConfig};
use rustix::fs::{Mode, OFlags, open as open_fd};
use zeroize::Zeroizing;

use crate::layout::Layout;

/// Maximum bytes read from any single local host config file (256 KiB).
pub const MAX_HOST_CONFIG_BYTES: usize = 256 * 1024;

/// Environment overrides respected during opt-in host provider discovery.
#[derive(Debug, Default, Clone)]
pub(crate) struct HostDiscoverEnv {
    pub opencode_config: Option<PathBuf>,
    pub opencode_config_dir: Option<PathBuf>,
    pub xdg_config_home: Option<PathBuf>,
    pub xdg_data_home: Option<PathBuf>,
}

impl HostDiscoverEnv {
    fn from_env() -> Self {
        let non_empty = |key: &str| std::env::var_os(key).filter(|v| !v.is_empty()).map(PathBuf::from);
        let abs_dir = |key: &str| non_empty(key).filter(|p| p.is_absolute());
        Self {
            opencode_config: non_empty("OPENCODE_CONFIG"),
            opencode_config_dir: non_empty("OPENCODE_CONFIG_DIR"),
            xdg_config_home: abs_dir("XDG_CONFIG_HOME"),
            xdg_data_home: abs_dir("XDG_DATA_HOME"),
        }
    }
}

/// Local filesystem adapter discovering custom provider configs on this computer.
/// Never runs automatically; only invoked on explicit user action.
#[derive(Debug, Clone)]
pub struct FsHostProviderDiscoverer {
    user_home: Option<PathBuf>,
    env: HostDiscoverEnv,
}

impl FsHostProviderDiscoverer {
    /// Builds a discoverer rooted at the current user's home directory,
    /// respecting `OPENCODE_CONFIG`, `OPENCODE_CONFIG_DIR`, `XDG_CONFIG_HOME`,
    /// and `XDG_DATA_HOME`.
    #[must_use]
    pub fn for_current_user() -> Self {
        Self {
            user_home: Layout::user_home().ok(),
            env: HostDiscoverEnv::from_env(),
        }
    }

    /// Builds a discoverer pinned to an explicit home directory (primarily for tests).
    #[must_use]
    pub fn new(user_home: impl Into<PathBuf>) -> Self {
        Self {
            user_home: Some(user_home.into()),
            env: HostDiscoverEnv::default(),
        }
    }
}

impl HostProviderDiscoverer for FsHostProviderDiscoverer {
    fn discover(&self) -> Result<Vec<ResolvedHostConfig>, AdapterError> {
        let Some(home) = &self.user_home else {
            return Ok(Vec::new());
        };
        Ok(discover_host_provider_configs_with_env(home, &self.env))
    }
}

/// Scans the fixed opt-in config locations under `user_home` read-only.
#[must_use]
pub fn discover_host_provider_configs(user_home: &Path) -> Vec<ResolvedHostConfig> {
    discover_host_provider_configs_with_env(user_home, &HostDiscoverEnv::default())
}

fn push_unique_path(list: &mut Vec<PathBuf>, path: PathBuf) {
    if !list.contains(&path) {
        list.push(path);
    }
}

fn opencode_config_paths(user_home: &Path, env: &HostDiscoverEnv) -> Vec<PathBuf> {
    const NAMES: [&str; 3] = ["opencode.json", "opencode.jsonc", "config.json"];
    let mut paths = Vec::new();
    if let Some(cfg) = &env.opencode_config {
        push_unique_path(&mut paths, cfg.clone());
    }
    if let Some(dir) = &env.opencode_config_dir {
        for name in NAMES {
            push_unique_path(&mut paths, dir.join(name));
        }
    }
    if let Some(xdg) = &env.xdg_config_home {
        for name in NAMES {
            push_unique_path(&mut paths, xdg.join("opencode").join(name));
        }
    }
    for name in NAMES {
        push_unique_path(&mut paths, user_home.join(".config/opencode").join(name));
    }
    paths
}

fn opencode_share_dirs(user_home: &Path, env: &HostDiscoverEnv) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(xdg) = &env.xdg_data_home {
        push_unique_path(&mut dirs, xdg.join("opencode"));
    }
    push_unique_path(&mut dirs, user_home.join(".local/share/opencode"));
    dirs
}

pub(crate) fn discover_host_provider_configs_with_env(
    user_home: &Path,
    env: &HostDiscoverEnv,
) -> Vec<ResolvedHostConfig> {
    let mut out = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();

    // OpenCode: OPENCODE_CONFIG, OPENCODE_CONFIG_DIR, $XDG_CONFIG_HOME/opencode, ~/.config/opencode
    for path in opencode_config_paths(user_home, env) {
        if let Some(text) = read_regular_file_bounded(&path) {
            for item in parse::parse_opencode(&text) {
                if seen_ids.insert(item.preview.id.clone()) {
                    out.push(item);
                }
            }
        }
    }

    // OpenCode v2.2+ SQLite ($XDG_DATA_HOME/opencode, ~/.local/share/opencode) + legacy auth.json
    for share_dir in opencode_share_dirs(user_home, env) {
        for item in opencode_db::discover_opencode_share_dir(&share_dir) {
            if seen_ids.insert(item.preview.id.clone()) {
                out.push(item);
            }
        }
    }

    // Claude: ~/.claude/settings.json
    if let Some(text) = read_regular_file_bounded(&user_home.join(".claude/settings.json")) {
        for item in parse::parse_claude(&text) {
            if seen_ids.insert(item.preview.id.clone()) {
                out.push(item);
            }
        }
    }

    // Codex: ~/.codex/config.toml and ~/.codex/auth.json
    if let Some(text) = read_regular_file_bounded(&user_home.join(".codex/config.toml")) {
        for item in toml_parse::parse_codex(&text) {
            if seen_ids.insert(item.preview.id.clone()) {
                out.push(item);
            }
        }
    }
    if let Some(text) = read_regular_file_bounded(&user_home.join(".codex/auth.json")) {
        for item in toml_parse::parse_codex_auth(&text) {
            if seen_ids.insert(item.preview.id.clone()) {
                out.push(item);
            }
        }
    }

    // Kimi: ~/.kimi/config.toml and ~/.kimi-code/config.toml
    for rel in [".kimi/config.toml", ".kimi-code/config.toml"] {
        if let Some(text) = read_regular_file_bounded(&user_home.join(rel)) {
            for item in toml_parse::parse_kimi(&text) {
                if seen_ids.insert(item.preview.id.clone()) {
                    out.push(item);
                }
            }
        }
    }

    out
}

/// Safely opens `path` without following symlinks or blocking on special files,
/// verifies it is a regular file, and reads at most [`MAX_HOST_CONFIG_BYTES`]
/// into a zeroizing buffer.
pub(crate) fn read_regular_file_bounded(path: &Path) -> Option<Zeroizing<String>> {
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let fd = open_fd(path, flags, Mode::empty()).ok()?;
    let file = File::from(fd);
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX_HOST_CONFIG_BYTES as u64 {
        return None;
    }
    let mut buf = Zeroizing::new(Vec::new());
    let limit = (MAX_HOST_CONFIG_BYTES + 1) as u64;
    file.take(limit).read_to_end(&mut buf).ok()?;
    if buf.len() > MAX_HOST_CONFIG_BYTES {
        return None;
    }
    let raw = std::mem::take(&mut *buf);
    match String::from_utf8(raw) {
        Ok(text) => Some(Zeroizing::new(text)),
        Err(err) => {
            let invalid = Zeroizing::new(err.into_bytes());
            Some(Zeroizing::new(String::from_utf8_lossy(&invalid).into_owned()))
        }
    }
}

#[cfg(test)]
#[path = "host_provider_discover_opencode_tests.rs"]
mod opencode_tests;

#[cfg(test)]
#[path = "host_provider_discover_tests.rs"]
mod tests;
