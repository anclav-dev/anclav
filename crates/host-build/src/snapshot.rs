//! Symlink-escape-checked APFS copy-on-write project snapshots ([ADR 0030]).
//!
//! Before running a host build, the synced project directory is scanned without
//! following symlinks to reject symlink escapes, hardlinks (`nlink > 1`), and
//! special files (FIFOs, sockets, devices), then cloned into a `0o700`
//! ephemeral scratch workspace (`work/<project>`) and re-verified post-copy.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

use crate::error::HostBuildError;
use crate::policy::{MAX_DIR_DEPTH, is_top_level_skipped_dir};
use crate::seatbelt::is_same_or_subpath_ci;
use crate::snapshot_copy::{clone_or_copy, create_private_dir, create_unique_work_dir, remove_tree_force};

/// Ephemeral isolated workspace created for a single host build.
///
/// Cleans up `work_root` automatically on drop unless [`Self::keep_on_drop`] is called.
#[derive(Debug)]
pub struct ProjectSnapshot {
    work_root: PathBuf,
    snapshot_dir: PathBuf,
    scratch_home: PathBuf,
    scratch_tmp: PathBuf,
    used_cow: bool,
    cleanup_on_drop: bool,
}

impl ProjectSnapshot {
    /// Parent ephemeral directory containing `work/`, `home/`, `tmp/`, and `profile.sb`.
    pub fn work_root(&self) -> &Path {
        &self.work_root
    }

    /// Canonical path to the isolated project snapshot directory (`work_root/work/<project>`).
    pub fn snapshot_dir(&self) -> &Path {
        &self.snapshot_dir
    }

    /// Canonical path to the isolated scratch `HOME` directory.
    pub fn scratch_home(&self) -> &Path {
        &self.scratch_home
    }

    /// Canonical path to the isolated scratch `TMPDIR` directory.
    pub fn scratch_tmp(&self) -> &Path {
        &self.scratch_tmp
    }

    /// Returns `true` if macOS APFS copy-on-write cloning (`cp -cPR`) succeeded.
    pub fn used_cow(&self) -> bool {
        self.used_cow
    }

    /// Disables automatic cleanup on drop (for callers that inspect outputs).
    pub fn keep_on_drop(&mut self) {
        self.cleanup_on_drop = false;
    }
}

impl Drop for ProjectSnapshot {
    fn drop(&mut self) {
        if self.cleanup_on_drop {
            remove_tree_force(&self.work_root);
        }
    }
}

/// Validates that `project_dir` contains no escaping symlinks, hardlinks, or special files.
pub fn validate_no_symlink_escapes(project_dir: &Path) -> Result<(), HostBuildError> {
    let canonical_root =
        fs::canonicalize(project_dir).map_err(|e| HostBuildError::io("canonicalize project root", e))?;
    if !canonical_root.is_dir() {
        return Err(HostBuildError::InvalidPath {
            path: canonical_root,
            reason: "project path is not a directory",
        });
    }
    scan_dir_safety(&canonical_root, &canonical_root, 0)
}

fn scan_dir_safety(root: &Path, dir: &Path, depth: usize) -> Result<(), HostBuildError> {
    if depth > MAX_DIR_DEPTH {
        return Err(HostBuildError::InvalidPath {
            path: dir.to_path_buf(),
            reason: "project directory nesting exceeds maximum depth",
        });
    }
    let mut subdirs = Vec::new();
    {
        let entries =
            fs::read_dir(dir).map_err(|e| HostBuildError::io("read directory during safety scan", e))?;
        for entry in entries {
            let entry = entry.map_err(|e| HostBuildError::io("read entry during safety scan", e))?;
            let path = entry.path();
            let meta = fs::symlink_metadata(&path)
                .map_err(|e| HostBuildError::io("stat entry during safety scan", e))?;
            let ft = meta.file_type();

            if ft.is_symlink() {
                validate_single_symlink(root, &path)?;
            } else if ft.is_dir() {
                if depth == 0 && is_top_level_skipped_dir(&entry.file_name().to_string_lossy()) {
                    continue;
                }
                subdirs.push(path);
            } else if ft.is_file() {
                if meta.nlink() > 1 {
                    return Err(HostBuildError::HardlinkRejected {
                        path,
                        nlink: meta.nlink(),
                    });
                }
            } else {
                return Err(HostBuildError::SpecialFileRejected { path });
            }
        }
    }
    for subdir in subdirs {
        scan_dir_safety(root, &subdir, depth + 1)?;
    }
    Ok(())
}

fn validate_single_symlink(root: &Path, link_abs: &Path) -> Result<(), HostBuildError> {
    let target = fs::read_link(link_abs).map_err(|e| HostBuildError::io("read symlink target", e))?;
    if target.is_absolute() {
        return Err(HostBuildError::SymlinkEscape {
            link: link_abs.to_path_buf(),
            target,
        });
    }

    let rel_link = link_abs
        .strip_prefix(root)
        .map_err(|_| HostBuildError::SymlinkEscape {
            link: link_abs.to_path_buf(),
            target: target.clone(),
        })?;

    let mut stack: Vec<String> = rel_link
        .parent()
        .into_iter()
        .flat_map(Path::components)
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();

    let mut seen_normal = false;
    for comp in target.components() {
        match comp {
            Component::RootDir | Component::Prefix(_) => {
                return Err(HostBuildError::SymlinkEscape {
                    link: link_abs.to_path_buf(),
                    target,
                });
            }
            Component::CurDir => {}
            Component::ParentDir => {
                if seen_normal || stack.pop().is_none() {
                    return Err(HostBuildError::SymlinkEscape {
                        link: link_abs.to_path_buf(),
                        target,
                    });
                }
            }
            Component::Normal(seg) => {
                seen_normal = true;
                stack.push(seg.to_string_lossy().into_owned());
            }
        }
    }

    if let Ok(resolved) = fs::canonicalize(link_abs)
        && !resolved.starts_with(root)
    {
        return Err(HostBuildError::SymlinkEscape {
            link: link_abs.to_path_buf(),
            target,
        });
    }

    Ok(())
}

/// Creates an isolated ephemeral copy-on-write snapshot of `project_dir` under `scratch_root`.
pub fn create_snapshot(
    project_dir: &Path,
    scratch_root: &Path,
    project_name: &str,
) -> Result<ProjectSnapshot, HostBuildError> {
    validate_project_name(project_name)?;
    let canonical_src = fs::canonicalize(project_dir)
        .map_err(|e| HostBuildError::io("canonicalize source project directory", e))?;
    validate_no_symlink_escapes(&canonical_src)?;

    fs::create_dir_all(scratch_root).map_err(|e| HostBuildError::io("create scratch root directory", e))?;
    let canonical_scratch =
        fs::canonicalize(scratch_root).map_err(|e| HostBuildError::io("canonicalize scratch root", e))?;

    if canonical_scratch.starts_with(&canonical_src)
        || is_same_or_subpath_ci(
            &canonical_scratch.to_string_lossy(),
            &canonical_src.to_string_lossy(),
        )
    {
        return Err(HostBuildError::InvalidPath {
            path: canonical_scratch,
            reason: "scratch_root must not be inside project_dir",
        });
    }

    let work_root = create_unique_work_dir(&canonical_scratch)?;
    let result = populate_snapshot(&canonical_src, &work_root, project_name);
    if result.is_err() {
        remove_tree_force(&work_root);
    }
    result
}

fn populate_snapshot(
    canonical_src: &Path,
    work_root: &Path,
    project_name: &str,
) -> Result<ProjectSnapshot, HostBuildError> {
    let scratch_home = work_root.join("home");
    let scratch_tmp = work_root.join("tmp");
    let work_container = work_root.join("work");
    let snapshot_dir = work_container.join(project_name);

    create_private_dir(&scratch_home, "create scratch home directory")?;
    create_private_dir(&scratch_tmp, "create scratch tmp directory")?;
    create_private_dir(&work_container, "create snapshot container directory")?;

    let used_cow = clone_or_copy(canonical_src, &snapshot_dir)?;

    // Re-validate after copy to close any TOCTOU window during cloning.
    validate_no_symlink_escapes(&snapshot_dir)?;

    Ok(ProjectSnapshot {
        work_root: fs::canonicalize(work_root)
            .map_err(|e| HostBuildError::io("canonicalize work root", e))?,
        snapshot_dir: fs::canonicalize(&snapshot_dir)
            .map_err(|e| HostBuildError::io("canonicalize snapshot directory", e))?,
        scratch_home: fs::canonicalize(&scratch_home)
            .map_err(|e| HostBuildError::io("canonicalize scratch home", e))?,
        scratch_tmp: fs::canonicalize(&scratch_tmp)
            .map_err(|e| HostBuildError::io("canonicalize scratch tmp", e))?,
        used_cow,
        cleanup_on_drop: true,
    })
}

pub(crate) fn validate_project_name(name: &str) -> Result<(), HostBuildError> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains('/')
        || name.contains('\\')
        || name.contains('\0')
    {
        return Err(HostBuildError::InvalidArgument {
            arg: name.to_owned(),
            reason: "project name must be a single non-empty path segment",
        });
    }
    Ok(())
}

#[cfg(test)]
#[path = "snapshot_tests.rs"]
mod tests;

#[cfg(test)]
mod skip_dir_tests {
    use super::*;

    #[test]
    fn skips_top_level_build_cache_dirs_with_hardlinks_in_safety_scan() {
        let dir = tempfile::tempdir().unwrap();
        let proj = dir.path().join("proj");
        let scratch = dir.path().join("scratch");
        fs::create_dir_all(proj.join("target/debug")).unwrap();
        fs::create_dir_all(proj.join("src")).unwrap();
        fs::write(proj.join("src/main.rs"), "fn main() {}\n").unwrap();
        let artifact = proj.join("target/debug/orig");
        fs::write(&artifact, "bin").unwrap();
        fs::hard_link(&artifact, proj.join("target/debug/linked")).unwrap();

        let snap = create_snapshot(&proj, &scratch, "proj").unwrap();
        assert!(snap.snapshot_dir().join("src/main.rs").is_file());
        assert!(!snap.snapshot_dir().join("target").exists());
    }
}
