//! Symlink safety resolution and two-pass chain filtering shared by live SSH
//! and offline ext4 portable user-data (`$HOME`) exporters and the `.tar.gz` validator.

use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use anclav_domain::{BUNDLE_MAX_USER_DATA_ENTRIES, BundleError};
use tar::{Builder, EntryType, Header};

use super::super::PortResult;
use super::super::disk::boxed;

/// Lexical resolution of a relative symlink target, plus every intermediate path
/// reached before a `..` component (so `dir/link/../../etc/passwd` cannot hide
/// traversal through `dir/link` after lexical cancellation).
pub(crate) struct ResolvedSymlink {
    pub(crate) resolved: PathBuf,
    pub(crate) traversed: Vec<PathBuf>,
}

/// Candidate symlink buffered during pass 1 so pass 2 can reject symlink chains
/// regardless of tar or filesystem entry order.
pub(crate) struct PendingSymlink {
    pub(crate) rel: PathBuf,
    pub(crate) target: PathBuf,
    pub(crate) resolved: ResolvedSymlink,
    pub(crate) mode: u32,
    pub(crate) mtime: u64,
}

/// Resolves a relative symlink target from `entry_rel` lexically inside `$HOME`.
/// Returns `None` if absolute, empty, escaping `$HOME`, or targeting `.ssh` or `.ssh/*`.
pub(crate) fn resolve_safe_symlink(entry_rel: &Path, target: &Path) -> Option<ResolvedSymlink> {
    if entry_rel.to_str() == Some(".ssh") {
        return None;
    }
    let target_str = target.to_str()?;
    if target_str.is_empty() || target_str.contains('\0') {
        return None;
    }
    let mut stack: Vec<std::ffi::OsString> = entry_rel
        .parent()
        .map(|p| {
            p.components()
                .filter_map(|c| match c {
                    Component::Normal(s) => Some(s.to_os_string()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    let mut traversed = Vec::new();
    for comp in target.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if stack.is_empty() {
                    return None;
                }
                let before_pop: PathBuf = stack.iter().collect();
                let before_str = before_pop.to_str()?;
                if before_str == ".ssh" || before_str.starts_with(".ssh/") {
                    return None;
                }
                traversed.push(before_pop);
                stack.pop()?;
            }
            Component::Normal(seg) => stack.push(seg.to_os_string()),
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    let resolved: PathBuf = stack.iter().collect();
    let res_str = resolved.to_str()?;
    if res_str == ".ssh" || res_str.starts_with(".ssh/") {
        return None;
    }
    Some(ResolvedSymlink { resolved, traversed })
}

/// Returns `true` if `resolved` or any intermediate path before `..` lands on
/// or traverses any symlink in `symlinks`.
pub(crate) fn symlink_hits_any(r: &ResolvedSymlink, symlinks: &BTreeSet<PathBuf>) -> bool {
    let hits = |p: &Path| symlinks.contains(p) || has_strict_ancestor_in(p, symlinks);
    hits(&r.resolved) || r.traversed.iter().any(|p| hits(p))
}

/// Returns `true` iff symlink `target` at `entry_rel` stays strictly inside `$HOME` and avoids `.ssh`.
#[cfg(test)]
pub(crate) fn is_safe_relative_symlink(entry_rel: &Path, target: &Path) -> bool {
    resolve_safe_symlink(entry_rel, target).is_some()
}

pub(crate) fn has_strict_ancestor_in(path: &Path, set: &BTreeSet<PathBuf>) -> bool {
    let mut cur = path.parent();
    while let Some(p) = cur {
        if p.as_os_str().is_empty() {
            break;
        }
        if set.contains(p) {
            return true;
        }
        cur = p.parent();
    }
    false
}

pub(crate) fn record_strict_ancestors(path: &Path, ancestors: &mut BTreeSet<PathBuf>) {
    let mut cur = path.parent();
    while let Some(p) = cur {
        if p.as_os_str().is_empty() {
            break;
        }
        ancestors.insert(p.to_path_buf());
        cur = p.parent();
    }
}

/// Pass 2 of symlink export: drops any symlink whose path collides with an ancestor
/// of emitted entries or whose resolved target lands on or traverses another symlink.
pub(crate) fn emit_filtered_symlinks<W: Write>(
    builder: &mut Builder<W>,
    pending: Vec<PendingSymlink>,
    ancestors: &BTreeSet<PathBuf>,
    kept_entries: &mut usize,
) -> PortResult<()> {
    let all_symlinks: BTreeSet<PathBuf> = pending
        .iter()
        .filter(|s| !ancestors.contains(&s.rel))
        .map(|s| s.rel.clone())
        .collect();
    let mut emitted = BTreeSet::new();
    for s in pending {
        if ancestors.contains(&s.rel)
            || emitted.contains(&s.rel)
            || has_strict_ancestor_in(&s.rel, &all_symlinks)
            || symlink_hits_any(&s.resolved, &all_symlinks)
        {
            continue;
        }
        *kept_entries += 1;
        if *kept_entries > BUNDLE_MAX_USER_DATA_ENTRIES {
            return Err(boxed(BundleError::TooLarge));
        }
        emitted.insert(s.rel.clone());
        let mut hdr = Header::new_gnu();
        hdr.set_entry_type(EntryType::Symlink);
        hdr.set_mode(s.mode & 0o0777);
        hdr.set_uid(0);
        hdr.set_gid(0);
        hdr.set_mtime(s.mtime);
        hdr.set_size(0);
        builder.append_link(&mut hdr, &s.rel, &s.target)?;
    }
    Ok(())
}
