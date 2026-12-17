//! A user's sign-in files overwritten and removed without being led
//! elsewhere (ADR 0037), the way `fd_files` reads and replaces settings: each
//! folder on the way opened from the one before with `O_NOFOLLOW`, so a link
//! anywhere on the path is never followed; a link in the file's own place goes
//! as a link; a folder has each of its files wiped the same way.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by the Linux-only modules")
)]

use std::fs::File;
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use anyhow::{Context, Result, bail};
use rustix::fs::{AtFlags, Dir, FileType, Mode, OFlags, fchmod, open, openat, statat, unlinkat};
use rustix::io::Errno;

use crate::fd_files::{open_dir_nofollow, wipe_unlinked};

/// The most of one file overwritten before it goes.
const OVERWRITE_MAX: u64 = 1 << 20;
/// Maximum directory nesting under one wipe target.
const MAX_DEPTH: usize = 128;
const DIR_FLAGS: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);
const WRONLY_FLAGS: OFlags = OFlags::WRONLY
    .union(OFlags::NOFOLLOW)
    .union(OFlags::NONBLOCK)
    .union(OFlags::CLOEXEC);
const RDONLY_FLAGS: OFlags = OFlags::RDONLY
    .union(OFlags::NOFOLLOW)
    .union(OFlags::NONBLOCK)
    .union(OFlags::CLOEXEC);

enum Work {
    Visit(Vec<String>),
    RemoveDir(Vec<String>),
}

/// Overwrites and removes one file or link at `path`: its parent directory may
/// be a link (e.g. dotfiles), while `path` itself is never followed
/// (`O_NOFOLLOW | O_NONBLOCK`), is unlinked before zeroing, preserves
/// hardlinked peers (`st_nlink == 0`), and handles `0400` sole-link files.
pub fn wipe_file(path: &Path) -> io::Result<()> {
    let (Some(parent), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    let dir_path = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    };
    let dir = open(
        dir_path,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(io::Error::from)?;
    let stat = statat(&dir, name, AtFlags::SYMLINK_NOFOLLOW).map_err(io::Error::from)?;
    match FileType::from_raw_mode(stat.st_mode) {
        FileType::Directory => Err(io::Error::from(Errno::ISDIR)),
        FileType::RegularFile => wipe_regular(&dir, name).map_err(io::Error::other),
        _ => match unlinkat(&dir, name, AtFlags::empty()) {
            Ok(()) | Err(Errno::NOENT) => Ok(()),
            Err(e) => Err(io::Error::from(e)),
        },
    }
}

/// Overwrites and removes `rel` (a path under `base`); nothing there or a
/// link or file on the way is done already: what lies behind is never reached.
pub fn wipe_nofollow(base: &Path, rel: &str) -> Result<()> {
    let parts: Vec<String> = rel
        .split('/')
        .filter(|p| !p.is_empty())
        .map(str::to_owned)
        .collect();
    if parts.is_empty() {
        return Ok(());
    }
    let root = open_dir_nofollow(base)?;
    let mut stack = vec![Work::Visit(parts)];
    while let Some(task) = stack.pop() {
        match task {
            Work::Visit(path) => visit_path(&root, &path, &mut stack)?,
            Work::RemoveDir(path) => remove_dir_at(&root, &path)?,
        }
    }
    Ok(())
}

/// Walks `parents` from `root` with `O_NOFOLLOW`, holding at most one open
/// directory fd along the walk (`None` when any component is absent or a link).
fn walk_dir(root: &OwnedFd, parents: &[String]) -> Result<Option<OwnedFd>> {
    let mut cur: Option<OwnedFd> = None;
    for part in parents {
        let base = cur.as_ref().unwrap_or(root);
        cur = match openat(base, part.as_str(), DIR_FLAGS, Mode::empty()) {
            Ok(next) => Some(next),
            Err(Errno::NOENT | Errno::NOTDIR | Errno::LOOP) => return Ok(None),
            Err(e) => return Err(e).with_context(|| format!("open {part}")),
        };
    }
    Ok(cur)
}

fn remove_dir_at(root: &OwnedFd, path: &[String]) -> Result<()> {
    let Some((name, parents)) = path.split_last() else {
        return Ok(());
    };
    let held = if parents.is_empty() {
        None
    } else {
        let Some(fd) = walk_dir(root, parents)? else {
            return Ok(());
        };
        Some(fd)
    };
    let dir = held.as_ref().unwrap_or(root);
    match unlinkat(dir, name.as_str(), AtFlags::REMOVEDIR) {
        Ok(()) | Err(Errno::NOENT) => Ok(()),
        Err(e) => Err(e).with_context(|| format!("remove {name}")),
    }
}

fn visit_path(root: &OwnedFd, path: &[String], stack: &mut Vec<Work>) -> Result<()> {
    let Some((name, parents)) = path.split_last() else {
        return Ok(());
    };
    let held = if parents.is_empty() {
        None
    } else {
        let Some(fd) = walk_dir(root, parents)? else {
            return Ok(());
        };
        Some(fd)
    };
    let dir = held.as_ref().unwrap_or(root);
    let stat = match statat(dir, name.as_str(), AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) => stat,
        Err(Errno::NOENT) => return Ok(()),
        Err(e) => return Err(e).with_context(|| format!("stat {name}")),
    };
    match FileType::from_raw_mode(stat.st_mode) {
        FileType::Directory => {
            if path.len() > MAX_DEPTH {
                bail!("directory nesting exceeds {MAX_DEPTH}");
            }
            let inner = match openat(dir, name.as_str(), DIR_FLAGS, Mode::empty()) {
                Ok(fd) => fd,
                Err(Errno::NOENT) => return Ok(()),
                Err(e) => return Err(e).with_context(|| format!("open {name}")),
            };
            if (stat.st_mode & 0o200) == 0 {
                let _ = fchmod(&inner, Mode::RUSR | Mode::WUSR | Mode::XUSR);
            }
            let names: Vec<String> = Dir::read_from(&inner)
                .with_context(|| format!("list {name}"))?
                .filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n != "." && n != "..")
                .collect();
            drop(inner);
            stack.push(Work::RemoveDir(path.to_owned()));
            for entry in names {
                let mut child = path.to_owned();
                child.push(entry);
                stack.push(Work::Visit(child));
            }
            Ok(())
        }
        FileType::RegularFile => wipe_regular(dir, name),
        _ => match unlinkat(dir, name.as_str(), AtFlags::empty()) {
            Ok(()) | Err(Errno::NOENT) => Ok(()),
            Err(e) => Err(e).with_context(|| format!("remove {name}")),
        },
    }
}

/// Opens `name` for zeroing after unlink: never follows symlinks, and widens
/// a read-only (`0400`) file only when it has no other hardlinks.
fn open_for_wipe(dir: &OwnedFd, name: &str) -> Result<Option<File>> {
    match openat(dir, name, WRONLY_FLAGS, Mode::empty()) {
        Ok(fd) => return Ok(Some(File::from(fd))),
        Err(Errno::NOENT | Errno::LOOP | Errno::NXIO) => return Ok(None),
        Err(Errno::ACCESS) => {}
        Err(e) => return Err(e).with_context(|| format!("open {name}")),
    }
    let Ok(ro) = openat(dir, name, RDONLY_FLAGS, Mode::empty()) else {
        return Ok(None);
    };
    let ro_file = File::from(ro);
    if ro_file.metadata().is_ok_and(|m| m.is_file() && m.nlink() == 1)
        && fchmod(&ro_file, Mode::RUSR | Mode::WUSR).is_ok()
        && let Ok(fd) = openat(dir, name, WRONLY_FLAGS, Mode::empty())
    {
        return Ok(Some(File::from(fd)));
    }
    Ok(None)
}

/// Unlinks `name` first, then overwrites and syncs its inode ONLY when no
/// other hardlink remains (`st_nlink == 0`), matching `fd_files::wipe_unlinked`.
fn wipe_regular(dir: &OwnedFd, name: &str) -> Result<()> {
    let file = open_for_wipe(dir, name)?;
    match unlinkat(dir, name, AtFlags::empty()) {
        Ok(()) | Err(Errno::NOENT) => {}
        Err(e) => return Err(e).with_context(|| format!("remove {name}")),
    }
    if let Some(file) = file {
        let meta = file.metadata()?;
        if meta.is_file() {
            let len = usize::try_from(meta.len().min(OVERWRITE_MAX)).unwrap_or(0);
            wipe_unlinked(&file, len).with_context(|| format!("wipe {name}"))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::Read;
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn a_link_on_the_way_or_in_place_is_never_followed() {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path();
        fs::create_dir_all(at.join("outside")).unwrap();
        fs::write(at.join("outside/kimi-code.json"), b"KEEP").unwrap();
        fs::create_dir_all(at.join("account")).unwrap();
        std::os::unix::fs::symlink(at.join("outside"), at.join("account/credentials")).unwrap();
        wipe_nofollow(&at.join("account"), "credentials/kimi-code.json").unwrap();
        wipe_nofollow(&at.join("account"), "credentials").unwrap();
        assert_eq!(fs::read(at.join("outside/kimi-code.json")).unwrap(), b"KEEP");
        assert!(
            fs::symlink_metadata(at.join("account/credentials")).is_err(),
            "the link went"
        );
        fs::create_dir_all(at.join("account/credentials/deep")).unwrap();
        fs::write(at.join("account/credentials/deep/kimi-code.json"), b"TOKEN").unwrap();
        wipe_nofollow(&at.join("account"), "credentials").unwrap();
        assert!(!at.join("account/credentials").exists());
        wipe_nofollow(&at.join("account"), "nothing/here").unwrap();
    }

    #[test]
    fn hardlinks_are_never_overwritten_while_sole_links_are_zeroed() {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path();
        fs::create_dir_all(at.join("account")).unwrap();
        let sole = at.join("account/sole.json");
        let shared = at.join("account/shared.json");
        let kept = at.join("kept.json");
        fs::write(&sole, b"SECRET-1").unwrap();
        fs::write(&shared, b"SECRET-2").unwrap();
        fs::hard_link(&shared, &kept).unwrap();

        let mut sole_before = File::open(&sole).unwrap();
        wipe_nofollow(&at.join("account"), "sole.json").unwrap();
        wipe_nofollow(&at.join("account"), "shared.json").unwrap();

        assert!(!sole.exists() && !shared.exists());
        let mut wiped = Vec::new();
        sole_before.read_to_end(&mut wiped).unwrap();
        assert_eq!(wiped, [0u8; 8], "sole link was overwritten with zeros");
        assert_eq!(
            fs::read(&kept).unwrap(),
            b"SECRET-2",
            "hardlinked peer was never overwritten"
        );
    }

    #[test]
    fn read_only_files_are_wiped_and_removed_without_mutating_hardlinks() {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path();
        fs::create_dir_all(at.join("account")).unwrap();
        let ro_sole = at.join("account/ro.json");
        fs::write(&ro_sole, b"READONLY").unwrap();
        let mut ro_before = File::open(&ro_sole).unwrap();
        fs::set_permissions(&ro_sole, fs::Permissions::from_mode(0o400)).unwrap();

        let ro_shared = at.join("account/ro-shared.json");
        let ro_kept = at.join("ro-kept.json");
        fs::write(&ro_shared, b"KEEP-RO!").unwrap();
        fs::hard_link(&ro_shared, &ro_kept).unwrap();
        fs::set_permissions(&ro_shared, fs::Permissions::from_mode(0o400)).unwrap();

        wipe_nofollow(&at.join("account"), "ro.json").unwrap();
        wipe_nofollow(&at.join("account"), "ro-shared.json").unwrap();

        assert!(!ro_sole.exists() && !ro_shared.exists());
        let mut wiped = Vec::new();
        ro_before.read_to_end(&mut wiped).unwrap();
        assert_eq!(
            wiped, [0u8; 8],
            "sole 0400 file was chmod'd, unlinked, and zeroed"
        );
        assert_eq!(fs::read(&ro_kept).unwrap(), b"KEEP-RO!");
        assert_eq!(
            fs::metadata(&ro_kept).unwrap().permissions().mode() & 0o777,
            0o400,
            "hardlinked 0400 file kept its permissions"
        );
    }

    #[test]
    fn deep_trees_are_wiped_iteratively_and_excessive_nesting_is_bounded() {
        let dir = tempfile::tempdir().unwrap();
        let account = dir.path().join("account");
        let mut deep = account.join("credentials");
        for _ in 0..80 {
            deep.push("d");
        }
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("tok"), b"SECRET").unwrap();
        wipe_nofollow(&account, "credentials").unwrap();
        assert!(!account.join("credentials").exists());

        let mut too_deep = account.join("nested");
        for _ in 0..(MAX_DEPTH + 2) {
            too_deep.push("x");
        }
        fs::create_dir_all(&too_deep).unwrap();
        assert!(wipe_nofollow(&account, "nested").is_err());
    }
}
