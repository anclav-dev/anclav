//! Directory scanning helpers for `policy.rs`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use super::{
    MAX_CARGO_TOML_PARSE_BYTES, MAX_DIR_DEPTH, TOP_LEVEL_SKIPPED_DIRS, is_cargo_toml, path_enters_skipped_dir,
};
use crate::error::HostBuildError;
use crate::policy_classify::{
    hash_all_in_dir, is_build_script, normalize_relative_path, record_cargo_extras, verify_contained_path,
};
use crate::policy_hash::hash_disk_entry;

#[derive(Default)]
struct CargoExtras {
    custom_builds: BTreeSet<String>,
    proc_macro_dirs: BTreeSet<String>,
    proc_macro_files: BTreeSet<String>,
}

pub(super) fn collect_directory_scripts(
    project_dir: &Path,
) -> Result<BTreeMap<String, String>, HostBuildError> {
    let canonical_root = fs::canonicalize(project_dir)
        .map_err(|e| HostBuildError::io("canonicalize project directory for policy", e))?;

    let mut scripts: BTreeMap<String, String> = BTreeMap::new();
    let mut extras = CargoExtras::default();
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
        &mut extras,
    )?;

    // Hash custom `[package] build = "..."` scripts referenced by `Cargo.toml`.
    for custom_rel in extras.custom_builds {
        let reason = "Cargo.toml [package] build path enters a skipped directory";
        if path_enters_skipped_dir(&custom_rel) {
            return Err(HostBuildError::InvalidPath {
                path: custom_rel.into(),
                reason,
            });
        }
        let full = canonical_root.join(&custom_rel);
        if let Ok(meta) = fs::symlink_metadata(&full) {
            let _ = verify_not_skipped_target(&canonical_root, &full, reason)?;
            scripts.insert(custom_rel, hash_disk_entry(&canonical_root, &full, &meta)?);
        }
    }

    // Validate and hash explicit `[lib] path = "..."` targets for proc-macro crates.
    for lib_rel in extras.proc_macro_files {
        let reason = "Cargo.toml [lib] path enters a skipped directory";
        if path_enters_skipped_dir(&lib_rel) {
            return Err(HostBuildError::InvalidPath {
                path: lib_rel.into(),
                reason,
            });
        }
        let full = canonical_root.join(&lib_rel);
        if let Ok(meta) = fs::symlink_metadata(&full) {
            let _ = verify_not_skipped_target(&canonical_root, &full, reason)?;
            scripts.insert(lib_rel, hash_disk_entry(&canonical_root, &full, &meta)?);
        }
    }

    // Hash full crate trees (respecting skipped dirs) of crates declaring `[lib] proc-macro = true`.
    for dir_rel in extras.proc_macro_dirs {
        let reason = "Cargo.toml proc-macro directory enters a skipped directory";
        if !dir_rel.is_empty() && path_enters_skipped_dir(&dir_rel) {
            return Err(HostBuildError::InvalidPath {
                path: dir_rel.into(),
                reason,
            });
        }
        let dir = if dir_rel.is_empty() {
            canonical_root.clone()
        } else {
            canonical_root.join(&dir_rel)
        };
        if fs::symlink_metadata(&dir).is_ok()
            && verify_not_skipped_target(&canonical_root, &dir, reason)?.is_dir()
        {
            let mut seen = BTreeSet::new();
            if let Ok(dir_meta) = fs::metadata(&dir) {
                seen.insert((dir_meta.dev(), dir_meta.ino()));
            }
            hash_all_in_dir(&canonical_root, &dir, 0, &mut seen, &mut scripts)?;
        }
    }

    Ok(scripts)
}

fn verify_not_skipped_target(
    canonical_root: &Path,
    path: &Path,
    reason: &'static str,
) -> Result<PathBuf, HostBuildError> {
    let resolved = verify_contained_path(canonical_root, path)?;
    if let Ok(resolved_rel) = resolved.strip_prefix(canonical_root)
        && path_enters_skipped_dir(&resolved_rel.to_string_lossy())
    {
        return Err(HostBuildError::InvalidPath {
            path: path.to_path_buf(),
            reason,
        });
    }
    Ok(resolved)
}

fn collect_build_scripts(
    root: &Path,
    dir: &Path,
    depth: usize,
    visited_dirs: &mut BTreeSet<(u64, u64)>,
    scripts: &mut BTreeMap<String, String>,
    extras: &mut CargoExtras,
) -> Result<(), HostBuildError> {
    if depth > MAX_DIR_DEPTH {
        return Err(HostBuildError::InvalidPath {
            path: dir.to_path_buf(),
            reason: "project directory nesting exceeds maximum depth",
        });
    }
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
                scan_node_modules_bin(root, &path.join(".bin"), depth + 2, visited_dirs, scripts, extras)?;
                continue;
            }
            if visited_dirs.insert((meta.dev(), meta.ino())) {
                collect_build_scripts(root, &path, depth + 1, visited_dirs, scripts, extras)?;
            }
            continue;
        }

        let rel = path.strip_prefix(root).map_err(|_| HostBuildError::InvalidPath {
            path: path.clone(),
            reason: "entry escaped project root during policy scan",
        })?;
        let normalized = normalize_relative_path(&rel.to_string_lossy());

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
                collect_build_scripts(root, &path, depth + 1, visited_dirs, scripts, extras)?;
                continue;
            }
        }

        if !is_build_script(&normalized) {
            continue;
        }

        if is_cargo_toml(&normalized) {
            if meta.file_type().is_file() {
                record_cargo_extras(
                    &normalized,
                    &path,
                    MAX_CARGO_TOML_PARSE_BYTES,
                    &mut extras.custom_builds,
                    &mut extras.proc_macro_dirs,
                    &mut extras.proc_macro_files,
                )?;
            } else if meta.file_type().is_symlink()
                && let Ok(resolved) = fs::canonicalize(&path)
            {
                if !resolved.starts_with(root) {
                    let target = fs::read_link(&path).unwrap_or(resolved);
                    return Err(HostBuildError::SymlinkEscape { link: path, target });
                }
                if fs::metadata(&resolved).is_ok_and(|m| m.is_file()) {
                    record_cargo_extras(
                        &normalized,
                        &resolved,
                        MAX_CARGO_TOML_PARSE_BYTES,
                        &mut extras.custom_builds,
                        &mut extras.proc_macro_dirs,
                        &mut extras.proc_macro_files,
                    )?;
                }
            }
        }

        scripts.insert(normalized, hash_disk_entry(root, &path, &meta)?);
    }
    Ok(())
}

fn scan_node_modules_bin(
    root: &Path,
    bin_dir: &Path,
    depth: usize,
    visited_dirs: &mut BTreeSet<(u64, u64)>,
    scripts: &mut BTreeMap<String, String>,
    extras: &mut CargoExtras,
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
            collect_build_scripts(root, bin_dir, depth, visited_dirs, scripts, extras)?;
        }
    } else if bin_meta.file_type().is_dir() && visited_dirs.insert((bin_meta.dev(), bin_meta.ino())) {
        collect_build_scripts(root, bin_dir, depth, visited_dirs, scripts, extras)?;
    }
    Ok(())
}
