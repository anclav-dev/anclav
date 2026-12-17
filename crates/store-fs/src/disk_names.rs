//! A path spelled as the disk spells it. On a volume that ignores case or
//! Unicode normalization (APFS by default), `canonicalize` keeps the spelling
//! it was given: `…/app` and `…/App` would read as two folders while they are
//! one, and two projects could share it.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::unix::fs::{DirEntryExt, MetadataExt};
use std::path::{Component, Path, PathBuf};

/// `real` (absolute, links resolved) with each name as its folder lists it; a
/// name that cannot be read back (a folder that cannot be listed) stays as given.
pub(crate) fn as_on_disk(real: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in real.components() {
        match part {
            Component::Normal(name) => {
                let listed = listed_name(&out, name).unwrap_or_else(|| name.to_owned());
                out.push(listed);
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// The name `parent` lists for its entry `name`: `name` itself when listed so,
/// else the entry that is the same file (same device and inode).
fn listed_name(parent: &Path, name: &OsStr) -> Option<OsString> {
    let want = fs::symlink_metadata(parent.join(name)).ok()?;
    let mut same = None;
    for entry in fs::read_dir(parent).ok()?.flatten() {
        let listed = entry.file_name();
        if listed == name {
            return Some(listed);
        }
        let is_same = same.is_none()
            && entry.ino() == want.ino()
            && fs::symlink_metadata(entry.path())
                .is_ok_and(|m| m.dev() == want.dev() && m.ino() == want.ino());
        if is_same {
            same = Some(listed);
        }
    }
    same
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_reads_as_its_folder_lists_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::create_dir(root.join("App")).unwrap();
        assert_eq!(as_on_disk(&root), root);
        assert_eq!(as_on_disk(&root.join("App")), root.join("App"));
        // A volume that ignores case: one folder, read by its own name.
        let other = root.join("app");
        if other.exists() {
            assert_eq!(as_on_disk(&other), root.join("App"));
        }
        // What is not there keeps its spelling.
        assert_eq!(as_on_disk(&root.join("none")), root.join("none"));
    }
}
