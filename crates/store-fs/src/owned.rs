//! Whether a file or folder is the person's alone to change: owned by them (or
//! by the system) and writable by no one else. Group write counts as no one
//! else only for the person's own private group (user private groups with a
//! umask of 002, where every new file is group-writable). A path is the
//! person's alone only when every folder above it is too: whoever can write a
//! folder on the way can rename what follows away and put their own in its
//! place. A sticky folder (`/tmp`) is no exception: it stops renames only while
//! the person's copy exists, and once it is gone (a reboot, the system's
//! cleaning) anyone can make the same name there.

use std::fs::{self, Metadata};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use nix::unistd::{Gid, Group, Uid, User};

const WORLD_WRITE: u32 = 0o002;
const GROUP_WRITE: u32 = 0o020;

/// `path` itself (a link is not followed, and is never the person's alone).
#[must_use]
pub fn only_ours(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| !m.file_type().is_symlink() && meta_only_ours(&m))
}

/// `path` and every folder above it, from `/` down (pass a canonical path: a
/// link on the way is refused): each is the person's or the system's, and
/// writable by no one else.
#[must_use]
pub fn only_ours_from_root(path: &Path) -> bool {
    if !path.is_absolute() {
        return false;
    }
    let mut cur = PathBuf::new();
    path.components().all(|part| {
        cur.push(part);
        fs::symlink_metadata(&cur).is_ok_and(|meta| !meta.file_type().is_symlink() && meta_only_ours(&meta))
    })
}

fn meta_only_ours(meta: &Metadata) -> bool {
    owner_ok(meta) && !shared_write(meta)
}

fn owner_ok(meta: &Metadata) -> bool {
    meta.uid() == Uid::current().as_raw() || meta.uid() == 0
}

/// Writable by others: anyone, or a group other than the person's private one.
fn shared_write(meta: &Metadata) -> bool {
    let mode = meta.mode();
    mode & WORLD_WRITE != 0 || (mode & GROUP_WRITE != 0 && !is_private_group(meta.gid()))
}

/// The person's primary group when it holds no one but them (named as they are).
fn is_private_group(gid: u32) -> bool {
    let Ok(Some(user)) = User::from_uid(Uid::current()) else {
        return false;
    };
    if user.gid.as_raw() != gid {
        return false;
    }
    Group::from_gid(Gid::from_raw(gid))
        .ok()
        .flatten()
        .is_some_and(|g| g.name == user.name && g.mem.iter().all(|m| *m == user.name))
}

/// A temporary folder whose every folder from the root is the test's user's
/// own: beside the test binary, never the shared `/tmp` (Linux's temporary
/// folder) that [`only_ours_from_root`] rightly refuses.
#[cfg(test)]
pub(crate) fn private_tempdir() -> tempfile::TempDir {
    let exe = std::env::current_exe().unwrap();
    tempfile::tempdir_in(exe.parent().unwrap()).unwrap()
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn chmod(path: &Path, mode: u32) {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }

    #[test]
    fn writable_by_others_or_a_link_is_not_ours() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("f");
        fs::write(&file, "x").unwrap();
        chmod(&file, 0o755);
        assert!(only_ours(&file));
        chmod(&file, 0o757);
        assert!(!only_ours(&file), "world-writable");
        let link = dir.path().join("l");
        std::os::unix::fs::symlink(&file, &link).unwrap();
        chmod(&file, 0o755);
        assert!(!only_ours(&link), "a link is never followed");
        assert!(!only_ours(&dir.path().join("missing")));
    }

    #[test]
    fn every_folder_from_the_root_counts_and_none_may_be_shared() {
        let dir = private_tempdir();
        let root = dir.path().canonicalize().unwrap();
        let file = root.join("team/me/anclav.AppImage");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "x").unwrap();
        for (p, mode) in [
            (&root.join("team"), 0o755),
            (&root.join("team/me"), 0o755),
            (&file, 0o755),
        ] {
            chmod(p, mode);
        }
        assert!(only_ours_from_root(&file));

        // A teammate could rename `me` away and put their own in its place.
        chmod(&root.join("team"), 0o777);
        assert!(!only_ours_from_root(&file), "shared folder above, not sticky");
        // Sticky like /tmp: once the person's copy is gone, anyone can make the name.
        chmod(&root.join("team"), 0o1777);
        assert!(!only_ours_from_root(&file), "sticky folder above");
        chmod(&root.join("team/me"), 0o1777);
        chmod(&root.join("team"), 0o755);
        assert!(!only_ours_from_root(&file), "sticky parent");
        chmod(&file, 0o757);
        assert!(!only_ours_from_root(&file), "the end itself is never shared");
        chmod(&file, 0o755);

        // Group-writable, not sticky: fine only for the person's private group.
        chmod(&root.join("team/me"), 0o755);
        chmod(&root.join("team"), 0o775);
        let gid = fs::metadata(root.join("team")).unwrap().gid();
        assert_eq!(only_ours_from_root(&file), is_private_group(gid));
        assert!(!only_ours_from_root(Path::new("relative/x")));
    }
}
