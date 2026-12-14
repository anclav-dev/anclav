//! `Script-Gated` trust policy for host builds ([ADR 0030]).
//!
//! Regular source edits (`.rs`, `.swift`, `.ts`, `.c`, `.h`, `.m`, etc.) leave
//! the build-script [`TrustDigest`] unchanged and auto-allow with zero clicks.
//! Any change to build-affecting scripts, manifests, or hooks produces a new
//! deterministic SHA-256 digest and returns [`TrustDecision::NeedsApproval`].

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::HostBuildError;
use crate::policy_cargo::extract_cargo_custom_build;
pub use crate::policy_classify::{is_build_script, normalize_relative_path};
use crate::policy_hash::{finalize_snapshot, hash_disk_entry, hash_regular_bytes, open_regular_nofollow};

/// Maximum `Cargo.toml` size read to extract `[package] build = "..."` (1 MiB).
const MAX_CARGO_TOML_PARSE_BYTES: u64 = 1024 * 1024;
/// Maximum directory recursion depth permitted while scanning or copying a project.
pub(crate) const MAX_DIR_DEPTH: usize = 128;
/// Top-level (depth 0) build/VCS cache directories skipped during scanning and snapshots.
pub(crate) const TOP_LEVEL_SKIPPED_DIRS: &[&str] = &[".git", "target", ".build", "deriveddata"];

/// Returns `true` if `dir_name` matches a top-level skipped build/VCS directory (case-insensitive).
pub(crate) fn is_top_level_skipped_dir(dir_name: &str) -> bool {
    let lower = dir_name.to_ascii_lowercase();
    TOP_LEVEL_SKIPPED_DIRS.contains(&lower.as_str())
}

/// Returns `true` if `rel_path` enters a top-level skipped directory (`.git`, `target`,
/// `.build`, `DerivedData`) or any `node_modules` directory (case-insensitive).
pub(crate) fn path_enters_skipped_dir(rel_path: &str) -> bool {
    let normalized = normalize_relative_path(rel_path);
    if normalized.is_empty() {
        return false;
    }
    let mut segments = normalized.split('/');
    if let Some(first) = segments.next()
        && (is_top_level_skipped_dir(first) || first.eq_ignore_ascii_case("node_modules"))
    {
        return true;
    }
    segments.any(|seg| seg.eq_ignore_ascii_case("node_modules"))
}

/// Exact length of a lowercase hex SHA-256 [`TrustDigest`].
pub const TRUST_DIGEST_HEX_LEN: usize = 64;

/// Deterministic lowercase hex SHA-256 digest over a project's build scripts.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TrustDigest(String);

impl TrustDigest {
    pub(crate) fn from_hex(hex: String) -> Self {
        Self(hex)
    }

    /// Parses and validates a 64-character lowercase hex SHA-256 digest.
    pub fn parse(hex: impl Into<String>) -> Option<Self> {
        let s = hex.into();
        if s.len() == TRUST_DIGEST_HEX_LEN && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            Some(Self(s))
        } else {
            None
        }
    }

    /// Returns the 64-character lowercase hex digest string.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Consumes the digest and returns the owned hex string.
    pub fn into_string(self) -> String {
        self.0
    }
}

impl fmt::Display for TrustDigest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Captured state of all build-affecting files in a project at one point in time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustSnapshot {
    pub digest: TrustDigest,
    /// Map of normalized relative build-script path to its SHA-256 hex entry hash.
    pub scripts: BTreeMap<String, String>,
}

impl TrustSnapshot {
    /// Converts this snapshot into an approved [`TrustBaseline`] for future builds.
    pub fn into_baseline(self) -> TrustBaseline {
        TrustBaseline {
            digest: self.digest,
            scripts: self.scripts,
        }
    }
}

/// User-approved build-script baseline persisted per project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustBaseline {
    pub digest: TrustDigest,
    pub scripts: BTreeMap<String, String>,
}

/// Result of evaluating a project against the `Script-Gated` trust policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrustDecision {
    /// Build-affecting files match the approved baseline (or none exist).
    AutoAllow { digest: TrustDigest },
    /// One or more build-affecting files are new, modified, or removed.
    NeedsApproval {
        changed_scripts: Vec<String>,
        digest: TrustDigest,
    },
}

/// Evaluates an in-memory set of `(relative_path, bytes)` project entries.
pub fn evaluate_entries<'a, I>(entries: I, approved: Option<&TrustBaseline>) -> (TrustSnapshot, TrustDecision)
where
    I: IntoIterator<Item = (&'a str, &'a [u8])>,
{
    let mut all_entries: BTreeMap<String, &'a [u8]> = BTreeMap::new();
    for (rel_path, bytes) in entries {
        let normalized = normalize_relative_path(rel_path);
        if !normalized.is_empty() {
            all_entries.insert(normalized, bytes);
        }
    }

    let mut custom_builds = BTreeSet::new();
    for (path, bytes) in &all_entries {
        if is_cargo_toml(path)
            && let Ok(text) = std::str::from_utf8(bytes)
            && let Ok(Some(custom)) = extract_cargo_custom_build(path, text)
        {
            custom_builds.insert(custom.to_ascii_lowercase());
        }
    }

    let mut scripts: BTreeMap<String, String> = BTreeMap::new();
    for (path, bytes) in &all_entries {
        if is_build_script(path) || custom_builds.contains(&path.to_ascii_lowercase()) {
            let hash = hash_regular_bytes(bytes);
            scripts.insert(path.clone(), hash);
        }
    }

    let snapshot = finalize_snapshot(scripts);
    let decision = decide(&snapshot, approved);
    (snapshot, decision)
}

/// Walks `project_dir` and evaluates its build scripts against an optional approved baseline.
pub fn evaluate_directory(
    project_dir: &Path,
    approved: Option<&TrustBaseline>,
) -> Result<(TrustSnapshot, TrustDecision), HostBuildError> {
    let canonical_root = fs::canonicalize(project_dir)
        .map_err(|e| HostBuildError::io("canonicalize project directory for policy", e))?;

    let mut scripts: BTreeMap<String, String> = BTreeMap::new();
    let mut custom_builds: BTreeSet<String> = BTreeSet::new();
    let mut visited_dirs: BTreeSet<(u64, u64)> = BTreeSet::new();
    if let Ok(root_meta) = fs::metadata(&canonical_root) {
        visited_dirs.insert((root_meta.dev(), root_meta.ino()));
    }

    collect_build_scripts(
        &canonical_root,
        &canonical_root,
        0,
        &mut visited_dirs,
        &mut scripts,
        &mut custom_builds,
    )?;

    // Hash any custom `[package] build = "..."` scripts referenced by `Cargo.toml`.
    for custom_rel in custom_builds {
        let full = canonical_root.join(&custom_rel);
        if let Ok(meta) = fs::symlink_metadata(&full) {
            let entry_hash = hash_disk_entry(&canonical_root, &full, &meta)?;
            scripts.insert(custom_rel, entry_hash);
        }
    }

    let snapshot = finalize_snapshot(scripts);
    let decision = decide(&snapshot, approved);
    Ok((snapshot, decision))
}

fn collect_build_scripts(
    root: &Path,
    dir: &Path,
    depth: usize,
    visited_dirs: &mut BTreeSet<(u64, u64)>,
    scripts: &mut BTreeMap<String, String>,
    custom_builds: &mut BTreeSet<String>,
) -> Result<(), HostBuildError> {
    if depth > MAX_DIR_DEPTH {
        return Err(HostBuildError::InvalidPath {
            path: dir.to_path_buf(),
            reason: "project directory nesting exceeds maximum depth",
        });
    }
    // Collect entries before recursing so `ReadDir` drops its FD (1 FD instead of O(depth)).
    let dir_entries: Vec<fs::DirEntry> = fs::read_dir(dir)
        .map_err(|e| HostBuildError::io("read project directory", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| HostBuildError::io("read directory entry", e))?;
    for entry in dir_entries {
        let path = entry.path();
        let meta = fs::symlink_metadata(&path).map_err(|e| HostBuildError::io("stat project entry", e))?;
        let name_lc = entry.file_name().to_string_lossy().to_ascii_lowercase();

        if meta.file_type().is_dir() {
            if depth == 0 && TOP_LEVEL_SKIPPED_DIRS.contains(&name_lc.as_str()) {
                continue;
            }
            if name_lc == "node_modules" {
                // Never blindly skip `node_modules/.bin`: verify containment and scan shims.
                let bin_dir = path.join(".bin");
                scan_node_modules_bin(root, &bin_dir, depth + 2, visited_dirs, scripts, custom_builds)?;
                continue;
            }
            if visited_dirs.insert((meta.dev(), meta.ino())) {
                collect_build_scripts(root, &path, depth + 1, visited_dirs, scripts, custom_builds)?;
            }
            continue;
        }

        let rel = path.strip_prefix(root).map_err(|_| HostBuildError::InvalidPath {
            path: path.clone(),
            reason: "entry escaped project root during policy scan",
        })?;
        let normalized = normalize_relative_path(&rel.to_string_lossy());

        // Follow internal directory symlinks with cycle detection so build scripts
        // behind internal links cannot be hidden.
        if meta.file_type().is_symlink()
            && let Ok(resolved) = fs::canonicalize(&path)
        {
            if !resolved.starts_with(root) {
                let target = fs::read_link(&path).unwrap_or(resolved);
                return Err(HostBuildError::SymlinkEscape { link: path, target });
            }
            if let Ok(target_meta) = fs::metadata(&resolved)
                && target_meta.is_dir()
                && visited_dirs.insert((target_meta.dev(), target_meta.ino()))
            {
                collect_build_scripts(root, &path, depth + 1, visited_dirs, scripts, custom_builds)?;
                continue;
            }
        }

        if !is_build_script(&normalized) {
            continue;
        }

        if is_cargo_toml(&normalized) {
            if meta.file_type().is_file() {
                record_cargo_custom_build(&normalized, &path, custom_builds)?;
            } else if meta.file_type().is_symlink()
                && let Ok(resolved) = fs::canonicalize(&path)
            {
                if !resolved.starts_with(root) {
                    let target = fs::read_link(&path).unwrap_or(resolved);
                    return Err(HostBuildError::SymlinkEscape { link: path, target });
                }
                if fs::metadata(&resolved).is_ok_and(|m| m.is_file()) {
                    record_cargo_custom_build(&normalized, &resolved, custom_builds)?;
                }
            }
        }

        let entry_hash = hash_disk_entry(root, &path, &meta)?;
        scripts.insert(normalized, entry_hash);
    }
    Ok(())
}

fn scan_node_modules_bin(
    root: &Path,
    bin_dir: &Path,
    depth: usize,
    visited_dirs: &mut BTreeSet<(u64, u64)>,
    scripts: &mut BTreeMap<String, String>,
    custom_builds: &mut BTreeSet<String>,
) -> Result<(), HostBuildError> {
    let Ok(bin_meta) = fs::symlink_metadata(bin_dir) else {
        return Ok(());
    };
    if bin_meta.file_type().is_symlink() {
        let Ok(resolved) = fs::canonicalize(bin_dir) else {
            return Ok(());
        };
        if !resolved.starts_with(root) {
            let target = fs::read_link(bin_dir).unwrap_or(resolved);
            return Err(HostBuildError::SymlinkEscape {
                link: bin_dir.to_path_buf(),
                target,
            });
        }
        if let Ok(target_meta) = fs::metadata(&resolved)
            && target_meta.is_dir()
            && visited_dirs.insert((target_meta.dev(), target_meta.ino()))
        {
            collect_build_scripts(root, bin_dir, depth, visited_dirs, scripts, custom_builds)?;
        }
    } else if bin_meta.file_type().is_dir() && visited_dirs.insert((bin_meta.dev(), bin_meta.ino())) {
        collect_build_scripts(root, bin_dir, depth, visited_dirs, scripts, custom_builds)?;
    }
    Ok(())
}

fn record_cargo_custom_build(
    normalized: &str,
    path: &Path,
    custom_builds: &mut BTreeSet<String>,
) -> Result<(), HostBuildError> {
    let file = open_regular_nofollow(path, "open Cargo.toml for build field")?;
    let mut raw = Vec::new();
    file.take(MAX_CARGO_TOML_PARSE_BYTES + 1)
        .read_to_end(&mut raw)
        .map_err(|e| HostBuildError::io("read Cargo.toml for build field", e))?;
    if raw.len() as u64 > MAX_CARGO_TOML_PARSE_BYTES {
        return Err(HostBuildError::InvalidPath {
            path: normalized.into(),
            reason: "Cargo.toml exceeds maximum parse size",
        });
    }
    let buf = String::from_utf8(raw).map_err(|_| HostBuildError::InvalidPath {
        path: normalized.into(),
        reason: "Cargo.toml is not valid UTF-8",
    })?;
    if let Some(custom) = extract_cargo_custom_build(normalized, &buf)? {
        custom_builds.insert(custom);
    }
    Ok(())
}

fn decide(snapshot: &TrustSnapshot, approved: Option<&TrustBaseline>) -> TrustDecision {
    match approved {
        None => {
            if snapshot.scripts.is_empty() {
                TrustDecision::AutoAllow {
                    digest: snapshot.digest.clone(),
                }
            } else {
                TrustDecision::NeedsApproval {
                    changed_scripts: snapshot.scripts.keys().cloned().collect(),
                    digest: snapshot.digest.clone(),
                }
            }
        }
        Some(baseline) if baseline.digest == snapshot.digest => TrustDecision::AutoAllow {
            digest: snapshot.digest.clone(),
        },
        Some(baseline) => {
            let mut changed = Vec::new();
            for (path, hash) in &snapshot.scripts {
                if baseline.scripts.get(path) != Some(hash) {
                    changed.push(path.clone());
                }
            }
            for path in baseline.scripts.keys() {
                if !snapshot.scripts.contains_key(path) {
                    changed.push(path.clone());
                }
            }
            changed.sort();
            TrustDecision::NeedsApproval {
                changed_scripts: changed,
                digest: snapshot.digest.clone(),
            }
        }
    }
}

fn is_cargo_toml(normalized: &str) -> bool {
    let lower = normalized.to_ascii_lowercase();
    lower == "cargo.toml" || lower.ends_with("/cargo.toml")
}

#[cfg(test)]
#[path = "policy_tests.rs"]
mod tests;
