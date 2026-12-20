//! Strictly opt-in, hardened read-only scanner for local host provider/endpoint
//! configurations (`OpenCode`, Claude Code, Codex, Kimi, Copilot, Cursor,
//! Antigravity).
//!
//! Opens candidate files with `O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC`,
//! verifies `metadata().is_file()`, caps reads at 256 KiB, never touches macOS
//! Keychain or Cursor `SQLite`, never logs secrets, and sanitizes all display
//! strings against `BiDi` overrides and control characters.

#[path = "host_provider_discover_extra.rs"]
mod extra;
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

use anclav_app::{AdapterError, HostConfigDestination, HostProviderDiscoverer, ResolvedHostConfig};
use anclav_domain::ApiKey;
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
    pub opencode_db: Option<PathBuf>,
    pub xdg_config_home: Option<PathBuf>,
    pub xdg_data_home: Option<PathBuf>,
    pub claude_config_dir: Option<PathBuf>,
    pub codex_home: Option<PathBuf>,
    pub kimi_code_home: Option<PathBuf>,
    pub copilot_home: Option<PathBuf>,
    pub cursor_config_dir: Option<PathBuf>,
}

impl HostDiscoverEnv {
    fn from_env() -> Self {
        let non_empty = |key: &str| std::env::var_os(key).filter(|v| !v.is_empty()).map(PathBuf::from);
        let abs_dir = |key: &str| non_empty(key).filter(|p| p.is_absolute());
        Self {
            opencode_config: non_empty("OPENCODE_CONFIG"),
            opencode_config_dir: non_empty("OPENCODE_CONFIG_DIR"),
            opencode_db: non_empty("OPENCODE_DB"),
            xdg_config_home: abs_dir("XDG_CONFIG_HOME"),
            xdg_data_home: abs_dir("XDG_DATA_HOME"),
            claude_config_dir: non_empty("CLAUDE_CONFIG_DIR"),
            codex_home: non_empty("CODEX_HOME"),
            kimi_code_home: non_empty("KIMI_CODE_HOME"),
            copilot_home: non_empty("COPILOT_HOME"),
            cursor_config_dir: non_empty("CURSOR_CONFIG_DIR"),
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
    /// respecting per-harness directory and XDG environment overrides.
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

    /// Adds an XDG-style config root (such as Windows `%APPDATA%` mapped via
    /// `ANCLAV_WIN_APPDATA_WSL`) scanned alongside `user_home`.
    #[must_use]
    pub fn with_config_dir(mut self, config_dir: impl Into<PathBuf>) -> Self {
        let dir = config_dir.into();
        if dir.is_absolute() {
            self.env.xdg_config_home = Some(dir);
        }
        self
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

pub(crate) fn push_unique_path(list: &mut Vec<PathBuf>, path: PathBuf) {
    if !list.contains(&path) {
        list.push(path);
    }
}

fn extend_unique(
    out: &mut Vec<ResolvedHostConfig>,
    seen_ids: &mut HashSet<String>,
    items: impl IntoIterator<Item = ResolvedHostConfig>,
) {
    for item in items {
        if seen_ids.insert(item.preview.id.clone()) {
            out.push(item);
        }
    }
}

/// Merges `opencode-cred:<slug>` entries from `opencode.db`/`auth.json` onto
/// matching `opencode:<slug>` `OwnModel` entries discovered from `opencode.json`
/// so API keys attach directly to the custom endpoint instead of colliding.
fn merge_opencode_creds(
    out: &mut Vec<ResolvedHostConfig>,
    seen_ids: &mut HashSet<String>,
    items: impl IntoIterator<Item = ResolvedHostConfig>,
) {
    for item in items {
        if let Some(cred_slug) = item.preview.id.strip_prefix("opencode-cred:")
            && let Some(existing) = out.iter_mut().find(|e| {
                e.preview.destination == HostConfigDestination::OwnModel
                    && e.preview.base_url.is_some()
                    && e.preview
                        .id
                        .strip_prefix("opencode:")
                        .is_some_and(|s| s.eq_ignore_ascii_case(cred_slug))
            })
        {
            let cred_key = item.api_key.or_else(|| {
                item.secret_vars
                    .first()
                    .and_then(|(_, v)| ApiKey::try_from(v.expose().to_owned()).ok())
            });
            if existing.api_key.is_none()
                && let Some(key) = cred_key
            {
                existing.api_key = Some(key);
                existing.preview.has_api_key = true;
            }
            if existing.preview.models.is_empty() && !item.preview.models.is_empty() {
                existing.preview.models = item.preview.models;
            }
            seen_ids.insert(item.preview.id);
            continue;
        }
        if seen_ids.insert(item.preview.id.clone()) {
            out.push(item);
        }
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

fn claude_dirs(user_home: &Path, env: &HostDiscoverEnv) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = &env.claude_config_dir {
        push_unique_path(&mut dirs, dir.clone());
    }
    push_unique_path(&mut dirs, user_home.join(".claude"));
    dirs
}

fn claude_json_paths(user_home: &Path, env: &HostDiscoverEnv) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(dir) = &env.claude_config_dir {
        push_unique_path(&mut paths, dir.join(".claude.json"));
    }
    push_unique_path(&mut paths, user_home.join(".claude.json"));
    paths
}

fn codex_dirs(user_home: &Path, env: &HostDiscoverEnv) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = &env.codex_home {
        push_unique_path(&mut dirs, dir.clone());
    }
    push_unique_path(&mut dirs, user_home.join(".codex"));
    dirs
}

fn kimi_config_paths(user_home: &Path, env: &HostDiscoverEnv) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(dir) = &env.kimi_code_home {
        push_unique_path(&mut paths, dir.join("config.toml"));
    }
    push_unique_path(&mut paths, user_home.join(".kimi-code/config.toml"));
    push_unique_path(&mut paths, user_home.join(".kimi/config.toml"));
    paths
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
            extend_unique(&mut out, &mut seen_ids, parse::parse_opencode(&text));
        }
    }

    // OpenCode v2.2+ SQLite (OPENCODE_DB, $XDG_DATA_HOME/opencode, ~/.local/share/opencode) + auth.json
    if let Some(db_path) = &env.opencode_db {
        merge_opencode_creds(
            &mut out,
            &mut seen_ids,
            opencode_db::discover_opencode_db_file(db_path),
        );
    }
    for share_dir in opencode_share_dirs(user_home, env) {
        merge_opencode_creds(
            &mut out,
            &mut seen_ids,
            opencode_db::discover_opencode_share_dir(&share_dir),
        );
    }

    // Claude Code: <CLAUDE_CONFIG_DIR>/settings.json, ~/.claude/settings.json, then .claude.json
    for dir in claude_dirs(user_home, env) {
        if let Some(text) = read_regular_file_bounded(&dir.join("settings.json")) {
            extend_unique(&mut out, &mut seen_ids, parse::parse_claude(&text));
        }
    }
    for path in claude_json_paths(user_home, env) {
        if let Some(text) = read_regular_file_bounded(&path) {
            extend_unique(&mut out, &mut seen_ids, parse::parse_claude_json(&text));
        }
    }

    // Codex CLI: <CODEX_HOME> / ~/.codex (config.toml and auth.json)
    for dir in codex_dirs(user_home, env) {
        if let Some(text) = read_regular_file_bounded(&dir.join("config.toml")) {
            extend_unique(&mut out, &mut seen_ids, toml_parse::parse_codex(&text));
        }
        if let Some(text) = read_regular_file_bounded(&dir.join("auth.json")) {
            extend_unique(&mut out, &mut seen_ids, toml_parse::parse_codex_auth(&text));
        }
    }

    // Kimi Code: <KIMI_CODE_HOME>/config.toml, ~/.kimi-code/config.toml, ~/.kimi/config.toml
    for path in kimi_config_paths(user_home, env) {
        if let Some(text) = read_regular_file_bounded(&path) {
            extend_unique(&mut out, &mut seen_ids, toml_parse::parse_kimi(&text));
        }
    }

    // Copilot CLI, Cursor agent, Antigravity CLI
    extend_unique(
        &mut out,
        &mut seen_ids,
        extra::discover_extra_harnesses(user_home, env),
    );

    out
}

/// How many configurations one of the person's config files offers, read by
/// the parser of `kind` (0 Codex, 1 Codex auth, 2 Kimi, 3 `OpenCode`,
/// 4 Claude `.claude.json`, 5 Copilot, 6 Cursor, 7 Antigravity, else Claude
/// `settings.json`): what the fuzz targets in `fuzz/` call.
#[cfg(feature = "fuzzing")]
pub fn fuzz_host_config(kind: u8, text: &str) -> usize {
    let parse = match kind {
        0 => toml_parse::parse_codex,
        1 => toml_parse::parse_codex_auth,
        2 => toml_parse::parse_kimi,
        3 => parse::parse_opencode,
        4 => parse::parse_claude_json,
        5 => extra::parse_copilot,
        6 => extra::parse_cursor,
        7 => extra::parse_antigravity_default,
        _ => parse::parse_claude,
    };
    parse(text).len()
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
#[path = "host_provider_discover_extra_tests.rs"]
mod extra_tests;

#[cfg(test)]
#[path = "host_provider_discover_opencode_tests.rs"]
mod opencode_tests;

#[cfg(test)]
#[path = "host_provider_discover_tests.rs"]
mod tests;
