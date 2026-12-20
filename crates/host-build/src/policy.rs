//! `Script-Gated` trust policy for host builds ([ADR 0030]).
//!
//! Regular source edits (`.rs`, `.swift`, `.ts`, `.c`, `.h`, `.m`, etc.) leave
//! the build-script [`TrustDigest`] unchanged and auto-allow with zero clicks.
//! Any change to build-affecting scripts, manifests, or hooks produces a new
//! deterministic SHA-256 digest and returns [`TrustDecision::NeedsApproval`].

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
#[cfg(test)]
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

#[path = "policy_scan.rs"]
mod scan;

use crate::error::HostBuildError;
use crate::policy_cargo::{extract_cargo_custom_build, extract_cargo_proc_macro};
use crate::policy_classify::is_under_dir;
pub use crate::policy_classify::{is_build_script, normalize_relative_path};
use crate::policy_hash::{finalize_snapshot, hash_regular_bytes};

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
    let mut proc_macro_dirs = BTreeSet::new();
    let mut proc_macro_files = BTreeSet::new();
    let mut invalid_manifests = Vec::new();
    for (path, bytes) in &all_entries {
        if is_cargo_toml(path) {
            let Ok(text) = std::str::from_utf8(bytes) else {
                invalid_manifests.push(path.clone());
                continue;
            };
            match extract_cargo_custom_build(path, text) {
                Ok(Some(custom)) => {
                    if path_enters_skipped_dir(&custom) {
                        invalid_manifests.push(path.clone());
                    } else {
                        custom_builds.insert(custom.to_ascii_lowercase());
                    }
                }
                Ok(None) => {}
                Err(_) => invalid_manifests.push(path.clone()),
            }
            match extract_cargo_proc_macro(path, text) {
                Ok(Some(pm)) => {
                    if let Some(lib_path) = pm.lib_path {
                        if path_enters_skipped_dir(&lib_path) {
                            invalid_manifests.push(path.clone());
                        } else {
                            let lib_parent = lib_path
                                .rsplit_once('/')
                                .map_or_else(String::new, |(parent, _)| parent.to_ascii_lowercase());
                            proc_macro_dirs.insert(lib_parent);
                            proc_macro_files.insert(lib_path.to_ascii_lowercase());
                        }
                    }
                    proc_macro_dirs.insert(pm.crate_dir.to_ascii_lowercase());
                }
                Ok(None) => {}
                Err(_) => invalid_manifests.push(path.clone()),
            }
        }
    }

    let mut scripts: BTreeMap<String, String> = BTreeMap::new();
    for (path, bytes) in &all_entries {
        let path_lc = path.to_ascii_lowercase();
        let is_proc_macro_src = !path_enters_skipped_dir(path)
            && (proc_macro_files.contains(&path_lc)
                || proc_macro_dirs.iter().any(|d| is_under_dir(&path_lc, d)));
        if is_build_script(path) || custom_builds.contains(&path_lc) || is_proc_macro_src {
            scripts.insert(path.clone(), hash_regular_bytes(bytes));
        }
    }

    let snapshot = finalize_snapshot(scripts);
    if !invalid_manifests.is_empty() {
        invalid_manifests.sort();
        invalid_manifests.dedup();
        let digest = snapshot.digest.clone();
        return (
            snapshot,
            TrustDecision::NeedsApproval {
                changed_scripts: invalid_manifests,
                digest,
            },
        );
    }
    let decision = decide(&snapshot, approved);
    (snapshot, decision)
}

/// Walks `project_dir` and evaluates its build scripts against an optional approved baseline.
pub fn evaluate_directory(
    project_dir: &Path,
    approved: Option<&TrustBaseline>,
) -> Result<(TrustSnapshot, TrustDecision), HostBuildError> {
    let scripts = scan::collect_directory_scripts(project_dir)?;
    let snapshot = finalize_snapshot(scripts);
    let decision = decide(&snapshot, approved);
    Ok((snapshot, decision))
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
