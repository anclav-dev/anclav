//! Tor client configuration, pluggable transport discovery (`obfs4` / `lyrebird`,
//! `snowflake`, `webtunnel`), and strict `0o700` per-profile storage setup.

use std::collections::BTreeSet;
use std::fs;
use std::net::SocketAddr;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};

use arti_client::TorClientConfig;
use arti_client::config::pt::TransportConfigBuilder;
use arti_client::config::{BridgeConfigBuilder, CfgPath, TorClientConfigBuilder};
use thiserror::Error;

/// Private directory permissions required for per-profile Tor state and cache.
const TOR_DIR_MODE: u32 = 0o700;
/// Maximum bridge lines accepted by the embedded Tor client.
const TOR_BRIDGES_MAX: usize = 16;
/// Maximum byte length of a single bridge line.
const TOR_BRIDGE_LINE_MAX: usize = 512;
/// POSIX world-writable mode bit rejected for PT binaries and their directories.
const WORLD_WRITABLE_BIT: u32 = 0o002;

const OBFS4_BINS: &[&str] = &["lyrebird", "obfs4proxy"];
const SNOWFLAKE_BINS: &[&str] = &["snowflake-client", "snowflake-pt-client"];
const WEBTUNNEL_BINS: &[&str] = &["webtunnel-client", "lyrebird"];

/// Standard absolute search locations because `anclav-vmm` runs with a cleared
/// environment (`env_clear`), so `PATH` may be absent.
const STANDARD_PT_DIRS: &[&str] = &["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"];

#[derive(Debug, Error)]
pub enum TorError {
    #[error("invalid Tor bridge line: {0}")]
    InvalidBridge(String),
    #[error(
        "Tor bridge transport '{transport}' requires {needed} to be installed \
         (for example via Homebrew or in PATH)"
    )]
    MissingTransport { transport: String, needed: String },
    #[error("Tor configuration error: {0}")]
    Config(String),
    #[error("Tor storage error: {0}")]
    Storage(String),
    #[error("Tor bootstrap failed: {0}")]
    Bootstrap(String),
    #[error("Tor bootstrap timed out")]
    BootstrapTimedOut,
}

/// Ensures `dir` exists and has strict `0o700` owner-only permissions.
pub(super) fn ensure_private_dir(dir: &Path) -> Result<(), TorError> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(TOR_DIR_MODE)
        .create(dir)
        .map_err(|e| TorError::Storage(format!("create {}: {e}", dir.display())))?;
    fs::set_permissions(dir, fs::Permissions::from_mode(TOR_DIR_MODE))
        .map_err(|e| TorError::Storage(format!("chmod {}: {e}", dir.display())))?;
    Ok(())
}

/// Builds an isolated `TorClientConfig` rooted strictly in `state_dir` / `cache_dir`
/// with `.onion` v3 support enabled and optional pluggable-transport bridges.
pub(super) fn build_client_config(
    state_dir: &Path,
    cache_dir: &Path,
    bridges: &[String],
) -> Result<TorClientConfig, TorError> {
    ensure_private_dir(state_dir)?;
    ensure_private_dir(cache_dir)?;

    let mut builder = TorClientConfigBuilder::from_directories(state_dir, cache_dir);
    builder.address_filter().allow_onion_addrs(true);

    if !bridges.is_empty() {
        configure_bridges(&mut builder, bridges)?;
    }

    builder.build().map_err(|e| TorError::Config(e.to_string()))
}

fn configure_bridges(builder: &mut TorClientConfigBuilder, bridges: &[String]) -> Result<(), TorError> {
    if bridges.len() > TOR_BRIDGES_MAX {
        return Err(TorError::InvalidBridge(format!(
            "at most {TOR_BRIDGES_MAX} bridge lines are allowed"
        )));
    }
    let mut needed_transports = BTreeSet::new();
    for line in bridges {
        if line.chars().any(char::is_control) {
            return Err(TorError::InvalidBridge(
                "bridge line must not contain control characters".into(),
            ));
        }
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.len() > TOR_BRIDGE_LINE_MAX {
            return Err(TorError::InvalidBridge(format!(
                "bridge line must be 1..={TOR_BRIDGE_LINE_MAX} bytes"
            )));
        }
        let parsed: BridgeConfigBuilder = trimmed
            .parse()
            .map_err(|e| TorError::InvalidBridge(format!("{e}")))?;
        builder.bridges().bridges().push(parsed);
        if let Some(transport) = bridge_transport_name(trimmed) {
            needed_transports.insert(transport.to_owned());
        }
    }

    for proto in needed_transports {
        let Some(candidates) = candidate_binaries(&proto) else {
            return Err(TorError::InvalidBridge(format!(
                "unsupported pluggable transport '{proto}'"
            )));
        };
        let Some(path) = find_transport_binary(candidates) else {
            let needed = candidates.join(" or ");
            return Err(TorError::MissingTransport {
                transport: proto,
                needed,
            });
        };
        let mut transport = TransportConfigBuilder::default();
        transport
            .protocols(vec![
                proto
                    .parse()
                    .map_err(|e| TorError::Config(format!("transport '{proto}': {e}")))?,
            ])
            .path(CfgPath::new_literal(path))
            .run_on_startup(true);
        builder.bridges().transports().push(transport);
    }

    Ok(())
}

/// Extracts the pluggable transport protocol name from a bridge line, or `None`
/// for a vanilla (non-PT) bridge line starting with `<ip>:<port>`.
pub(super) fn bridge_transport_name(line: &str) -> Option<&str> {
    let mut parts = line.split_whitespace();
    let first = parts.next()?;
    let head = if first.eq_ignore_ascii_case("bridge") {
        parts.next()?
    } else {
        first
    };
    if head.parse::<SocketAddr>().is_ok() {
        None
    } else {
        Some(head)
    }
}

fn candidate_binaries(transport: &str) -> Option<&'static [&'static str]> {
    match transport {
        "obfs4" => Some(OBFS4_BINS),
        "snowflake" => Some(SNOWFLAKE_BINS),
        "webtunnel" => Some(WEBTUNNEL_BINS),
        _ => None,
    }
}

fn find_transport_binary(candidates: &[&str]) -> Option<PathBuf> {
    let search_dirs = transport_search_dirs();
    for name in candidates {
        for dir in &search_dirs {
            if let Some(resolved) = validated_executable(&dir.join(name)) {
                return Some(resolved);
            }
        }
    }
    None
}

fn is_safe_search_dir(dir: &Path) -> bool {
    dir.is_absolute()
        && fs::metadata(dir)
            .map(|m| m.is_dir() && (m.permissions().mode() & WORLD_WRITABLE_BIT) == 0)
            .unwrap_or(false)
}

fn transport_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut push_safe = |p: PathBuf| {
        if is_safe_search_dir(&p) && !dirs.contains(&p) {
            dirs.push(p);
        }
    };
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        push_safe(exe_dir.join("../Resources/tor-pt"));
        push_safe(exe_dir.join("../Resources"));
        push_safe(exe_dir.to_path_buf());
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for entry in std::env::split_paths(&path_var) {
            push_safe(entry);
        }
    }
    for std_dir in STANDARD_PT_DIRS {
        push_safe(PathBuf::from(std_dir));
    }
    dirs
}

/// Canonicalizes `path` and verifies it is an absolute regular executable that
/// is not world-writable and resides in a non-world-writable parent directory.
fn validated_executable(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    let canon = fs::canonicalize(path).ok()?;
    if !canon.is_absolute() {
        return None;
    }
    let meta = fs::metadata(&canon).ok()?;
    let mode = meta.permissions().mode();
    if !meta.is_file() || (mode & 0o111) == 0 || (mode & WORLD_WRITABLE_BIT) != 0 {
        return None;
    }
    let parent = canon.parent()?;
    if !is_safe_search_dir(parent) {
        return None;
    }
    Some(canon)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transport_name_extraction_handles_prefix_and_vanilla_bridges() {
        assert_eq!(
            bridge_transport_name("Bridge obfs4 192.0.2.1:443 ABC cert=xyz iat-mode=0"),
            Some("obfs4")
        );
        assert_eq!(
            bridge_transport_name("snowflake 192.0.2.3:80 ABC"),
            Some("snowflake")
        );
        assert_eq!(
            bridge_transport_name("webtunnel [2001:db8::1]:443 ABC url=https://example.com/a"),
            Some("webtunnel")
        );
        assert_eq!(
            bridge_transport_name("192.0.2.9:9001 0123456789ABCDEF0123456789ABCDEF01234567"),
            None
        );
        assert_eq!(candidate_binaries("obfs4"), Some(OBFS4_BINS));
        assert_eq!(candidate_binaries("unknown"), None);
    }

    #[test]
    fn direct_tor_config_builds_with_private_directories() {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("tor-state");
        let cache = tmp.path().join("tor-cache");
        let cfg = build_client_config(&state, &cache, &[]).unwrap();
        let _ = cfg;
        assert_eq!(fs::metadata(&state).unwrap().permissions().mode() & 0o777, 0o700);
        assert_eq!(fs::metadata(&cache).unwrap().permissions().mode() & 0o777, 0o700);
    }

    #[test]
    fn invalid_and_unbounded_bridges_fail_closed() {
        let tmp = tempfile::tempdir().unwrap();
        let check = |lines: Vec<String>| {
            build_client_config(&tmp.path().join("state"), &tmp.path().join("cache"), &lines).unwrap_err()
        };
        assert!(matches!(
            check(vec!["not a valid bridge".into()]),
            TorError::InvalidBridge(_)
        ));
        assert!(matches!(
            check(vec!["obfs4 192.0.2.1:443\nextra".into()]),
            TorError::InvalidBridge(_)
        ));
        assert!(matches!(
            check(vec![format!(
                "obfs4 192.0.2.1:443 {}",
                "a".repeat(TOR_BRIDGE_LINE_MAX)
            )]),
            TorError::InvalidBridge(_)
        ));
        let vanilla = "192.0.2.9:9001 0123456789ABCDEF0123456789ABCDEF01234567".to_owned();
        assert!(matches!(
            check(vec![vanilla; TOR_BRIDGES_MAX + 1]),
            TorError::InvalidBridge(_)
        ));
        assert!(matches!(
            check(vec![
                "faketransport 192.0.2.1:443 0123456789ABCDEF0123456789ABCDEF01234567".into()
            ]),
            TorError::InvalidBridge(_)
        ));
    }

    #[test]
    fn validated_executable_rejects_world_writable_or_relative_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let safe_dir = tmp.path().join("safe");
        fs::create_dir(&safe_dir).unwrap();
        fs::set_permissions(&safe_dir, fs::Permissions::from_mode(0o755)).unwrap();

        let good = safe_dir.join("lyrebird");
        fs::write(&good, b"#!/bin/sh\n").unwrap();
        fs::set_permissions(&good, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(validated_executable(&good).is_some());
        assert!(validated_executable(Path::new("relative/lyrebird")).is_none());

        // World-writable binary rejected.
        let ww_bin = safe_dir.join("bad-bin");
        fs::write(&ww_bin, b"#!/bin/sh\n").unwrap();
        fs::set_permissions(&ww_bin, fs::Permissions::from_mode(0o777)).unwrap();
        assert!(validated_executable(&ww_bin).is_none());

        // Binary inside world-writable directory rejected.
        let ww_dir = tmp.path().join("world");
        fs::create_dir(&ww_dir).unwrap();
        fs::set_permissions(&ww_dir, fs::Permissions::from_mode(0o777)).unwrap();
        let in_ww = ww_dir.join("lyrebird");
        fs::write(&in_ww, b"#!/bin/sh\n").unwrap();
        fs::set_permissions(&in_ww, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(validated_executable(&in_ww).is_none());
    }
}
