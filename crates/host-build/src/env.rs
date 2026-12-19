//! Host environment discovery for offline sandboxed macOS builds ([ADR 0030]).
//!
//! Shared by both `anclav-cli` and `anclav-desktop` so host identity,
//! read-only toolchain caches, scrubbed tool `PATH`, and the private `0o700`
//! scratch directory have one single source of truth.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::{self, DirBuilder, Permissions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::full_runner::LocalFullMacConfig;
use crate::runner::{DEFAULT_TOOL_SEARCH_PATH, LocalSandboxedMacConfig};

/// Where each Safe-mode bridge makes its own folder, named by random hex
/// (`runner_place`): on macOS `/var/folders/<token>/…` would show every build a
/// token stable for this user on this computer, shared by all profiles. Kept
/// outside `real_home` and `ANCLAV_HOME` (both denied by the cage).
#[cfg(target_os = "macos")]
pub const SCRATCH_BASE: &str = "/private/tmp";
#[cfg(not(target_os = "macos"))]
pub const SCRATCH_BASE: &str = "/var/tmp";
/// Owner-only permissions enforced on `scratch_root` (also fails with `EPERM`
/// if a pre-existing directory is owned by another user).
const SCRATCH_DIR_MODE: u32 = 0o700;
const OPT_HOMEBREW_BIN: &str = "/opt/homebrew/bin";
const USR_LOCAL_BIN: &str = "/usr/local/bin";
const SYSTEM_BIN_DIRS: &[&str] = &["/usr/bin", "/bin", "/usr/sbin", "/sbin"];
const XCODE_SELECT: &str = "/usr/bin/xcode-select";

/// Discovered host build environment ready to construct [`LocalSandboxedMacConfig`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostEnv {
    pub host_home: PathBuf,
    pub host_username: String,
    pub host_hostname: String,
    pub scratch_root: PathBuf,
    pub cargo_home_readonly: Option<PathBuf>,
    pub rustup_home_readonly: Option<PathBuf>,
    pub developer_dir: Option<PathBuf>,
    pub tool_search_path: String,
}

impl HostEnv {
    /// Discovers host user identity, hostname, read-only toolchain cache locations,
    /// scrubbed tool search `PATH`, and the scratch base (outside `anclav_home`).
    pub fn discover(anclav_home: &Path) -> io::Result<Self> {
        if anclav_home.as_os_str().is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "anclav_home must not be empty",
            ));
        }
        let (host_username, host_home) = discover_host_user()?;
        let host_hostname = read_host_hostname();
        let scratch_root = PathBuf::from(SCRATCH_BASE);
        // The bridge's own folder is made under it at its first run, never here.
        ensure_scratch_disjoint(
            &canonicalize_best_effort(&scratch_root),
            &canonicalize_best_effort(anclav_home),
        )?;

        let cargo_home_readonly = env_dir("CARGO_HOME").or_else(|| existing_dir(host_home.join(".cargo")));
        let rustup_home_readonly = env_dir("RUSTUP_HOME").or_else(|| existing_dir(host_home.join(".rustup")));
        let developer_dir = env_dir("DEVELOPER_DIR").or_else(selected_developer_dir);
        let tool_search_path = build_tool_search_path(cargo_home_readonly.as_deref());

        Ok(Self {
            host_home,
            host_username,
            host_hostname,
            scratch_root,
            cargo_home_readonly,
            rustup_home_readonly,
            developer_dir,
            tool_search_path,
        })
    }

    /// Builds a [`LocalSandboxedMacConfig`] scoped to `anclav_home`.
    #[allow(
        clippy::wrong_self_convention,
        reason = "keeps HostEnv reusable across builds while matching shared runner API"
    )]
    pub fn into_local_sandbox_config(&self, anclav_home: &Path) -> LocalSandboxedMacConfig {
        let mut cfg = LocalSandboxedMacConfig::new(
            self.scratch_root.clone(),
            self.host_home.clone(),
            self.host_username.clone(),
            self.host_hostname.clone(),
        );
        cfg.anclav_home = Some(anclav_home.to_path_buf());
        cfg.cargo_home_readonly.clone_from(&self.cargo_home_readonly);
        cfg.rustup_home_readonly.clone_from(&self.rustup_home_readonly);
        cfg.developer_dir.clone_from(&self.developer_dir);
        cfg.tool_search_path.clone_from(&self.tool_search_path);
        cfg
    }

    /// Builds a [`LocalFullMacConfig`] for direct host execution in Full mode.
    #[allow(
        clippy::wrong_self_convention,
        reason = "keeps HostEnv reusable across builds while matching shared runner API"
    )]
    pub fn into_local_full_config(&self) -> LocalFullMacConfig {
        let mut cfg = LocalFullMacConfig::new(
            self.host_home.clone(),
            self.host_username.clone(),
            self.host_hostname.clone(),
        );
        cfg.developer_dir.clone_from(&self.developer_dir);
        cfg.cargo_home.clone_from(&self.cargo_home_readonly);
        cfg.tool_search_path.clone_from(&self.tool_search_path);
        cfg
    }
}

/// The developer directory the person selected (`xcode-select -p`): Xcode's or the
/// Command Line Tools'.
fn selected_developer_dir() -> Option<PathBuf> {
    read_command_trimmed(XCODE_SELECT, &["-p"])
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_dir())
}

/// Ensures `path` exists as a real private directory (`0o700`), rejecting symlinks and regular files.
pub fn ensure_private_scratch_root(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            DirBuilder::new()
                .recursive(true)
                .mode(SCRATCH_DIR_MODE)
                .create(path)
                .map_err(|err| io_ctx(&err, "create host build scratch root", path))?;
        }
        Err(e) => return Err(io_ctx(&e, "inspect host build scratch root", path)),
    }
    let meta = fs::symlink_metadata(path).map_err(|e| io_ctx(&e, "stat host build scratch root", path))?;
    if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "host build scratch root {} must be a private directory, not a symlink or file",
                path.display()
            ),
        ));
    }
    fs::set_permissions(path, Permissions::from_mode(SCRATCH_DIR_MODE))
        .map_err(|e| io_ctx(&e, "restrict permissions on host build scratch root", path))?;
    Ok(())
}

/// Reads the local host's hostname (used for output privacy redaction).
pub fn read_host_hostname() -> String {
    read_command_trimmed("/bin/hostname", &[])
        .or_else(|| read_command_trimmed("hostname", &[]))
        .unwrap_or_default()
}

/// Builds a scrubbed colon-separated `PATH` from optional `cargo_home/bin`,
/// `/opt/homebrew/bin`, `/usr/local/bin`, and [`DEFAULT_TOOL_SEARCH_PATH`],
/// deduplicating entries and filtering out non-existent or relative directories.
pub fn build_tool_search_path(cargo_home: Option<&Path>) -> String {
    let cargo_bin = cargo_home.filter(|p| p.is_absolute()).map(|p| p.join("bin"));
    let mut candidates: Vec<&Path> = Vec::new();
    if let Some(ref bin) = cargo_bin {
        candidates.push(bin.as_path());
    }
    candidates.push(Path::new(OPT_HOMEBREW_BIN));
    candidates.push(Path::new(USR_LOCAL_BIN));
    candidates.extend(DEFAULT_TOOL_SEARCH_PATH.split(':').map(Path::new));
    dedup_existing_abs_dirs(candidates)
}

/// Merges the current process `PATH` with [`build_tool_search_path`] for `CARGO_HOME`
/// (falling back to `host_home/.cargo`), inserting missing preferred directories
/// (`CARGO_HOME/bin`, `/opt/homebrew/bin`, `/usr/local/bin`) ahead of `/usr/bin`
/// so real installs beat macOS `/usr/bin` stubs under launchd's minimal `PATH`.
pub fn merged_tool_search_path(host_home: &Path) -> OsString {
    let cargo_home = env_dir("CARGO_HOME").unwrap_or_else(|| host_home.join(".cargo"));
    let current = std::env::var_os("PATH");
    let fallback = build_tool_search_path(Some(&cargo_home));
    merge_tool_search_path(current.as_deref(), &fallback)
}

fn merge_tool_search_path(current: Option<&std::ffi::OsStr>, fallback: &str) -> OsString {
    let mut dirs: Vec<PathBuf> = current
        .map(|p| {
            std::env::split_paths(p)
                .filter(|d| !d.as_os_str().is_empty())
                .collect()
        })
        .unwrap_or_default();
    let mut seen: HashSet<PathBuf> = dirs
        .iter()
        .map(|d| fs::canonicalize(d).unwrap_or_else(|_| d.clone()))
        .collect();
    let mut missing_preferred = Vec::new();
    let mut missing_system = Vec::new();
    for dir in std::env::split_paths(fallback).filter(|d| !d.as_os_str().is_empty()) {
        let key = fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
        if !seen.insert(key) {
            continue;
        }
        if is_system_bin_dir(&dir) {
            missing_system.push(dir);
        } else {
            missing_preferred.push(dir);
        }
    }
    let insert_at = dirs
        .iter()
        .position(|d| is_system_bin_dir(d))
        .unwrap_or(dirs.len());
    dirs.splice(insert_at..insert_at, missing_preferred);
    dirs.extend(missing_system);
    std::env::join_paths(dirs).unwrap_or_else(|_| OsString::from(fallback))
}

fn is_system_bin_dir(dir: &Path) -> bool {
    SYSTEM_BIN_DIRS.iter().any(|&sys| dir == Path::new(sys))
}

fn dedup_existing_abs_dirs<'a>(dirs: impl IntoIterator<Item = &'a Path>) -> String {
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut parts: Vec<String> = Vec::new();
    for dir in dirs {
        if !dir.is_absolute() || !dir.is_dir() {
            continue;
        }
        let Ok(canonical) = fs::canonicalize(dir) else {
            continue;
        };
        if !canonical.is_dir() || !seen.insert(canonical.clone()) {
            continue;
        }
        if let Some(s) = canonical.to_str() {
            parts.push(s.to_owned());
        }
    }
    parts.join(":")
}

fn ensure_scratch_disjoint(scratch_canon: &Path, anclav_canon: &Path) -> io::Result<()> {
    if scratch_canon.starts_with(anclav_canon) || anclav_canon.starts_with(scratch_canon) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "host build scratch root {} must not overlap anclav home {}",
                scratch_canon.display(),
                anclav_canon.display()
            ),
        ));
    }
    Ok(())
}

fn canonicalize_best_effort(path: &Path) -> PathBuf {
    if let Ok(canon) = fs::canonicalize(path) {
        return canon;
    }
    let mut tail = Vec::new();
    let mut cur = path;
    while let Some(name) = cur.file_name() {
        tail.push(name.to_os_string());
        let Some(parent) = cur.parent() else {
            break;
        };
        if let Ok(mut canon) = fs::canonicalize(parent) {
            for part in tail.into_iter().rev() {
                canon.push(part);
            }
            return canon;
        }
        cur = parent;
    }
    path.to_path_buf()
}

fn discover_host_user() -> io::Result<(String, PathBuf)> {
    let username = read_command_trimmed("/usr/bin/id", &["-un"])
        .or_else(|| read_command_trimmed("id", &["-un"]))
        .or_else(|| env_non_empty("USER"))
        .or_else(|| env_non_empty("LOGNAME"))
        .unwrap_or_default();

    let home = lookup_os_home(&username)
        .or_else(|| std::env::home_dir().filter(|p| p.is_absolute()))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "could not resolve absolute host user home directory",
            )
        })?;

    Ok((username, home))
}

#[cfg(any(target_os = "macos", test))]
fn parse_dscl_home(stdout: &str) -> Option<PathBuf> {
    let mut lines = stdout.lines();
    while let Some(line) = lines.next() {
        if let Some(rest) = line.strip_prefix("NFSHomeDirectory:") {
            let inline = rest.trim();
            let raw = if inline.is_empty() {
                lines.next()?.trim()
            } else {
                inline
            };
            let path = PathBuf::from(raw);
            return path.is_absolute().then_some(path);
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn lookup_os_home(username: &str) -> Option<PathBuf> {
    if username.is_empty() || username.contains('/') || username == "." || username == ".." {
        return None;
    }
    let out = Command::new("/usr/bin/dscl")
        .args([".", "-read", &format!("/Users/{username}"), "NFSHomeDirectory"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    parse_dscl_home(&String::from_utf8_lossy(&out.stdout))
}

#[cfg(not(target_os = "macos"))]
fn lookup_os_home(username: &str) -> Option<PathBuf> {
    if username.is_empty() || username.contains(':') {
        return None;
    }
    let out = Command::new("getent").args(["passwd", username]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let raw = text.lines().next()?.split(':').nth(5)?.trim();
    let path = PathBuf::from(raw);
    path.is_absolute().then_some(path)
}

fn read_command_trimmed(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let trimmed = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (!trimmed.is_empty()).then_some(trimmed)
}

fn env_non_empty(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_dir())
}

fn existing_dir(path: PathBuf) -> Option<PathBuf> {
    path.is_dir().then_some(path)
}

fn io_ctx(err: &io::Error, op: &str, path: &Path) -> io::Error {
    io::Error::new(err.kind(), format!("{op} {}: {err}", path.display()))
}

#[cfg(test)]
#[path = "env_tests.rs"]
mod tests;
