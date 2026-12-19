//! What a clone of a home folder must not keep ([`crate::runner_place`]): links
//! that lead back into the home (`readlink` would give a build the person's home
//! path and user name), and a stale state when something deep inside changed.

use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::os::unix::fs::{MetadataExt, symlink};
use std::path::{Component, Path, PathBuf};

use crate::error::HostBuildError;
use crate::seatbelt::{ensure_not_sensitive, home_sensitive_denies, validate_sbpl_path};

/// How deep [`fingerprint`] looks: a toolchain's `lib/rustlib/<target>` and
/// rustup's component lists change with `rustup component add` or an update.
const FINGERPRINT_DEPTH: usize = 4;
/// Most entries [`fingerprint`] looks at (a huge folder is stamped by its top).
const FINGERPRINT_MAX: usize = 4096;

/// Where a link of a clone should lead now.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Relink {
    /// Leave it as it is: an absolute target outside the home, spelled without it.
    Keep,
    /// Point it here instead: the shortest relative path inside the clone, or a
    /// real path outside the home.
    To(PathBuf),
    /// A narrow developer-tool place of the home ([`NARROW_TOOL_PLACES`]): the
    /// caller clones it (a readable root of the build) and points the link at
    /// the clone.
    Follow(PathBuf),
    /// Anything else of the home (its top, what holds it, a private folder), or a
    /// gone target spelled through the home: the link goes.
    Drop,
}

/// Narrow program-holding places under the home that a symlink inside a cloned
/// tool folder may be followed into: `(relative prefix, required depth beneath)`.
/// Whole manager roots (`.cargo`, `.rustup`, `Library/Developer`, …) are never
/// followed so credentials, signing profiles, and other projects' build products
/// cannot be cloned into a Safe-mode build.
const NARROW_TOOL_PLACES: &[(&str, usize)] = &[
    (".rustup/toolchains", 1),
    (".cargo/bin", 1),
    ("Library/Developer/Toolchains", 1),
    (".pyenv/versions", 1),
    (".nvm/versions/node", 1),
    (".sdkman/candidates", 2),
    (".asdf/installs", 2),
    (".volta/tools/image", 2),
    (".local/share/mise/installs", 2),
];

/// The person's home, as the link checks need it: its real path and user name.
#[derive(Debug, Clone)]
pub(crate) struct Home {
    pub(crate) path: PathBuf,
    pub(crate) user: String,
}

impl Home {
    /// `home`, and its last part as the user name.
    pub(crate) fn of(home: &Path) -> Self {
        let user = home
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        Self {
            path: home.to_path_buf(),
            user,
        }
    }

    /// Whether `text` names the home or the user (any letter case).
    fn named_in(&self, text: &str) -> bool {
        let lower = text.to_lowercase();
        (!self.user.is_empty() && lower.contains(&self.user.to_lowercase()))
            || lower.contains(&self.path.to_string_lossy().to_lowercase())
    }

    /// Whether `real` (a real path) lies in the home.
    fn holds(&self, real: &Path) -> bool {
        within(real, &self.path)
    }

    /// Whether `real` is inside one of the narrow program-holding places
    /// ([`NARROW_TOOL_PLACES`] or `Applications/Xcode*.app`).
    fn tool_place(&self, real: &Path) -> bool {
        NARROW_TOOL_PLACES.iter().any(|(place, min_depth)| {
            strip_ci(real, &self.path.join(place)).is_some_and(|rel| rel.components().count() >= *min_depth)
        }) || strip_ci(real, &self.path.join("Applications"))
            .and_then(|rel| rel.components().next().map(|c| PathBuf::from(c.as_os_str())))
            .is_some_and(|app| {
                let xcode = app.to_string_lossy().to_lowercase().starts_with("xcode");
                xcode && app.extension().is_some_and(|e| e.eq_ignore_ascii_case("app"))
            })
    }

    /// Whether `real` does not overlap any sensitive subpath of the home
    /// ([`crate::seatbelt::ensure_not_sensitive`]).
    fn not_sensitive(&self, real: &Path) -> bool {
        let home_path = data_less(&self.path);
        let target_path = data_less(real);
        let (Ok(home_str), Ok(target_str)) = (
            validate_sbpl_path(&home_path, false),
            validate_sbpl_path(&target_path, false),
        ) else {
            return false;
        };
        let denies = home_sensitive_denies(&home_str);
        ensure_not_sensitive(&target_str, &home_str, &denies).is_ok()
    }
}

/// What to do with a link at `link` (its path in `source`, the folder cloned)
/// whose stored target is `target`. Judged on the real target (resolved in the
/// source tree: links followed, `..` climbs worked out, letter case and the data
/// volume's spelling ignored), and on the stored text: no link of a clone may
/// name the home or the user.
pub(crate) fn relink(link: &Path, target: &Path, source: &Path, home: &Home) -> Relink {
    let dir = link.parent().unwrap_or(source);
    let joined = if target.is_absolute() {
        target.to_path_buf()
    } else {
        dir.join(target)
    };
    let named = home.named_in(&target.to_string_lossy());
    match fs::canonicalize(&joined) {
        Ok(real) if within(&real, source) => {
            let rel_target = strip_ci(&real, source).unwrap_or_default();
            let up = strip_ci(dir, source).map_or(0, |d| d.components().count());
            let shortest: PathBuf = std::iter::repeat_n(Component::ParentDir.as_os_str(), up)
                .map(PathBuf::from)
                .chain(std::iter::once(rel_target))
                .collect();
            Relink::To(shortest)
        }
        // The home itself or what holds it: never followed, never kept.
        Ok(real) if within(&home.path, &real) => Relink::Drop,
        Ok(real) if home.holds(&real) && home.tool_place(&real) && home.not_sensitive(&real) => {
            Relink::Follow(real)
        }
        Ok(real) if home.holds(&real) => Relink::Drop,
        Ok(real) if named || !target.is_absolute() => Relink::To(real),
        // Gone: harmless outside the home, dropped when it names the home or
        // climbs out of the clone.
        Err(_) if named || !target.is_absolute() && !within(&normal(&joined), source) => Relink::Drop,
        _ => Relink::Keep,
    }
}

/// `path` without the data volume's prefix (`/System/Volumes/Data/Users/…` is `/Users/…`).
fn data_less(path: &Path) -> PathBuf {
    path.strip_prefix("/System/Volumes/Data")
        .map_or_else(|_| path.to_path_buf(), |rest| Path::new("/").join(rest))
}

/// Whether `path` is `base` or inside it, ignoring letter case and the data
/// volume's spelling (APFS: `/users/Alice` and `/System/Volumes/Data/Users/alice` are `/Users/alice`).
pub(crate) fn within(path: &Path, base: &Path) -> bool {
    strip_ci(path, base).is_some()
}

/// `path` relative to `base` (see [`within`]).
pub(crate) fn strip_ci(path: &Path, base: &Path) -> Option<PathBuf> {
    let (path, base) = (data_less(path), data_less(base));
    let mut parts = path.components();
    for want in base.components() {
        let have = parts.next()?;
        if !have.as_os_str().eq_ignore_ascii_case(want.as_os_str()) {
            return None;
        }
    }
    Some(parts.as_path().to_path_buf())
}

/// Every link under `clone` (not followed) with the path it has in `source`.
pub(crate) fn links(clone: &Path, source: &Path) -> Vec<(PathBuf, PathBuf, PathBuf)> {
    let mut out = Vec::new();
    let mut todo = vec![PathBuf::new()];
    while let Some(rel) = todo.pop() {
        let here = clone.join(&rel);
        let Ok(meta) = fs::symlink_metadata(&here) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            if let Ok(target) = fs::read_link(&here) {
                out.push((here, source.join(&rel), target));
            }
        } else if meta.is_dir()
            && let Ok(entries) = fs::read_dir(&here)
        {
            todo.extend(entries.flatten().map(|e| rel.join(e.file_name())));
        }
    }
    out
}

/// Replaces the link at `at` with one to `to`.
pub(crate) fn point(at: &Path, to: &Path) -> Result<(), HostBuildError> {
    fs::remove_file(at).map_err(|e| HostBuildError::io("replace a link in a tool clone", e))?;
    symlink(to, at).map_err(|e| HostBuildError::io("replace a link in a tool clone", e))
}

/// Drops the link at `at`.
pub(crate) fn drop_link(at: &Path) -> Result<(), HostBuildError> {
    fs::remove_file(at).map_err(|e| HostBuildError::io("drop a link in a tool clone", e))
}

/// `path` with `.` and `..` worked out by name alone.
fn normal(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

/// A cheap stamp of `path`: the names, sizes and times of its entries a few
/// levels down, so a change deep inside (a component added) makes a new clone.
pub(crate) fn fingerprint(path: &Path) -> Option<u64> {
    let mut hasher = DefaultHasher::new();
    let mut todo = vec![(path.to_path_buf(), 0usize)];
    let mut seen = 0usize;
    while let Some((here, depth)) = todo.pop() {
        let meta = fs::symlink_metadata(&here).ok()?;
        (
            here.strip_prefix(path).ok(),
            meta.size(),
            meta.mtime(),
            meta.mtime_nsec(),
        )
            .hash(&mut hasher);
        seen += 1;
        if seen >= FINGERPRINT_MAX || depth >= FINGERPRINT_DEPTH || !meta.is_dir() {
            continue;
        }
        if let Ok(entries) = fs::read_dir(&here) {
            let mut names: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
            names.sort();
            todo.extend(names.into_iter().map(|p| (p, depth + 1)));
        }
    }
    Some(hasher.finish())
}

#[cfg(test)]
#[path = "runner_place_links_tests.rs"]
mod tests;
