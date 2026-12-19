//! A user's small files read and replaced without being led elsewhere: a
//! folder opened once and its file named in it (`O_NOFOLLOW`, so a link in
//! the file's place is refused, never replaced or followed), a new copy
//! written beside it and renamed over it, the folder synced. Reads never
//! wait on a pipe (`O_NONBLOCK`) and take regular files only. Shared by the
//! workspace trust and the accounts' sign-outs.

use std::borrow::Cow;
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::fs::{FileExt, MetadataExt};
use std::path::Path;

use anclav_domain::SqlitePages;
use anyhow::{Context, Result, bail};
use rustix::fs::{AtFlags, Gid, Mode, OFlags, Uid, fchmod, fchown, fsync, open, openat, renameat, unlinkat};

/// Only the owner may read or write a file written here.
pub const FILE_MODE: Mode = Mode::RUSR.union(Mode::WUSR);

/// A folder, a link to one followed: for the user's own folders, where only
/// a link in a file's own place is refused.
pub fn open_dir(path: &Path) -> Result<OwnedFd> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC;
    open(path, flags, Mode::empty()).with_context(|| format!("open directory {}", path.display()))
}

pub fn open_dir_nofollow(path: &Path) -> Result<OwnedFd> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    open(path, flags, Mode::empty()).with_context(|| format!("open directory {}", path.display()))
}

/// Opens `rel` step by step beneath `base`, refusing any symlink along the path.
pub fn open_nofollow(base: &OwnedFd, rel: &str) -> Result<OwnedFd> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mut parts = rel.split('/');
    let first = parts.next().unwrap_or(rel);
    let mut fd = openat(base, first, flags, Mode::empty()).with_context(|| format!("open {first}"))?;
    for part in parts {
        fd = openat(&fd, part, flags, Mode::empty()).with_context(|| format!("open {part}"))?;
    }
    Ok(fd)
}

/// `name` in `dir`, at most `max_bytes`; `None` when it is not there. A link,
/// a pipe or a folder in its place is an error.
pub fn read_fd_bounded(dir: &OwnedFd, name: &str, max_bytes: u64) -> Result<Option<Vec<u8>>> {
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let fd = match openat(dir, name, flags, Mode::empty()) {
        Ok(fd) => fd,
        Err(rustix::io::Errno::NOENT) => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("open {name}")),
    };
    read_regular(&File::from(fd), max_bytes)
        .with_context(|| format!("read {name}"))
        .map(Some)
}

/// Outcome of reading an optional regular file bounded by size.
#[derive(Debug)]
pub enum FileRead {
    Bytes(Vec<u8>),
    Missing,
    Unreadable,
}

/// Outcome of checking whether a token file exists and is non-empty without
/// reading its contents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilePresence {
    NonEmpty,
    EmptyOrMissing,
    Unreadable,
}

/// Reads `path` (following symlinks) up to `max_bytes`, distinguishing a
/// missing file (`ENOENT`) from an unreadable, non-regular, or oversized one.
pub fn read_path_checked(path: &Path, max_bytes: u64) -> FileRead {
    let flags = OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let fd = match open(path, flags, Mode::empty()) {
        Ok(fd) => fd,
        Err(rustix::io::Errno::NOENT) => return FileRead::Missing,
        Err(_) => return FileRead::Unreadable,
    };
    match read_regular(&File::from(fd), max_bytes) {
        Ok(bytes) => FileRead::Bytes(bytes),
        Err(_) => FileRead::Unreadable,
    }
}

/// Checks whether `path` is a readable non-empty regular file without reading
/// its bytes: `ENOENT` or a 0-byte regular file is `EmptyOrMissing`; permission
/// errors or non-regular files (dir/FIFO) are `Unreadable`.
pub fn check_file_presence(path: &Path) -> FilePresence {
    let flags = OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let fd = match open(path, flags, Mode::empty()) {
        Ok(fd) => fd,
        Err(rustix::io::Errno::NOENT) => return FilePresence::EmptyOrMissing,
        Err(_) => return FilePresence::Unreadable,
    };
    match File::from(fd).metadata() {
        Ok(meta) if meta.is_file() && meta.len() > 0 => FilePresence::NonEmpty,
        Ok(meta) if meta.is_file() => FilePresence::EmptyOrMissing,
        _ => FilePresence::Unreadable,
    }
}

/// The file at `path` (links followed: only read), at most `max_bytes`;
/// `None` when it is not there, not a regular file, or too big. A pipe in its
/// place answers at once instead of waiting for a writer.
pub fn read_path_bounded(path: &Path, max_bytes: u64) -> Option<Vec<u8>> {
    match read_path_checked(path, max_bytes) {
        FileRead::Bytes(bytes) => Some(bytes),
        FileRead::Missing | FileRead::Unreadable => None,
    }
}

/// A regular file read by offset (`pread`), never whole: a database of any
/// size is read a page at a time.
#[derive(Debug)]
pub struct FilePages {
    file: File,
    len: u64,
}

impl FilePages {
    /// The file at `path` (links followed: only read); `None` when it is not
    /// there or not a regular file.
    pub fn open(path: &Path) -> Option<Self> {
        let flags = OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC;
        let file = File::from(open(path, flags, Mode::empty()).ok()?);
        let meta = file.metadata().ok()?;
        meta.is_file().then(|| Self {
            file,
            len: meta.len(),
        })
    }

    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

impl SqlitePages for FilePages {
    fn bytes_at(&self, offset: u64, len: usize) -> Option<Cow<'_, [u8]>> {
        let end = offset.checked_add(u64::try_from(len).ok()?)?;
        if end > self.len {
            return None;
        }
        let mut buf = vec![0u8; len];
        self.file.read_exact_at(&mut buf, offset).ok()?;
        Some(Cow::Owned(buf))
    }
}

fn read_regular(file: &File, max_bytes: u64) -> Result<Vec<u8>> {
    let meta = file.metadata()?;
    if !meta.is_file() {
        bail!("not a regular file");
    }
    if meta.len() > max_bytes {
        bail!("over its size limit");
    }
    let mut buf = Vec::new();
    file.take(max_bytes + 1).read_to_end(&mut buf)?;
    if buf.len() as u64 > max_bytes {
        bail!("over its size limit");
    }
    Ok(buf)
}

/// What becomes of the old copy a replacement takes the place of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OldCopy {
    /// Unlinked by the rename, as it is.
    Keep,
    /// Overwritten with zeros once it is out of place: it held a secret.
    Wipe,
}

/// Replaces `name` in `dir` with what `transform` makes of it (nothing: left
/// as it is): written to a new file beside it, synced, renamed over it, and
/// the folder synced. A failed write leaves no new file behind.
pub fn update_fd_file(
    dir: &OwnedFd,
    name: &str,
    max_bytes: u64,
    owner: Option<(u32, u32)>,
    transform: impl FnOnce(Option<&[u8]>) -> Result<Option<Vec<u8>>>,
) -> Result<()> {
    replace_fd_file(dir, name, max_bytes, owner, OldCopy::Keep, transform)
}

/// [`update_fd_file`], saying what becomes of the old copy.
pub fn replace_fd_file(
    dir: &OwnedFd,
    name: &str,
    max_bytes: u64,
    owner: Option<(u32, u32)>,
    old_copy: OldCopy,
    transform: impl FnOnce(Option<&[u8]>) -> Result<Option<Vec<u8>>>,
) -> Result<()> {
    // To be wiped, it is opened once, read and later overwritten through the
    // same handle, held across the rename.
    let (existing, old) = match old_copy {
        // Written as root for the user: the old copy is read only when it is
        // the user's own and has no other name (a hard link to a file the
        // user may not read would have its bytes copied out).
        OldCopy::Keep => match owner {
            Some((uid, _)) => (read_owned(dir, name, max_bytes, uid)?, None),
            None => (read_fd_bounded(dir, name, max_bytes)?, None),
        },
        OldCopy::Wipe => {
            let flags = OFlags::RDWR | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
            match openat(dir, name, flags, Mode::empty()) {
                Ok(fd) => {
                    let file = File::from(fd);
                    let bytes = read_regular(&file, max_bytes).with_context(|| format!("read {name}"))?;
                    (Some(bytes), Some(file))
                }
                Err(rustix::io::Errno::NOENT) => (None, None),
                Err(e) => return Err(e).with_context(|| format!("open {name}")),
            }
        }
    };
    let Some(next) = transform(existing.as_deref())? else {
        return Ok(());
    };
    let tmp = format!(".{name}.tmp.{}", std::process::id());
    let _ = unlinkat(dir, &tmp, AtFlags::empty());
    let written = write_new(dir, &tmp, owner, &next)
        .and_then(|()| renameat(dir, &tmp, dir, name).with_context(|| format!("replace {name}")));
    if let Err(e) = written {
        let _ = unlinkat(dir, &tmp, AtFlags::empty());
        return Err(e);
    }
    // Replaced: the old copy is wiped even when the folder's sync fails.
    let synced = fsync(dir).with_context(|| format!("sync the folder of {name}"));
    if let (Some(old), Some(was)) = (old, existing) {
        wipe_unlinked(&old, was.len())?;
    }
    synced
}

/// `name` in `dir` as [`read_fd_bounded`] reads it, refused unless it is
/// owned by `uid` and has one name only.
fn read_owned(dir: &OwnedFd, name: &str, max_bytes: u64, uid: u32) -> Result<Option<Vec<u8>>> {
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let fd = match openat(dir, name, flags, Mode::empty()) {
        Ok(fd) => fd,
        Err(rustix::io::Errno::NOENT) => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("open {name}")),
    };
    let file = File::from(fd);
    let meta = file.metadata().with_context(|| format!("stat {name}"))?;
    if meta.uid() != uid || meta.nlink() != 1 {
        bail!("{name} is not the user's own single file");
    }
    read_regular(&file, max_bytes)
        .with_context(|| format!("read {name}"))
        .map(Some)
}

/// Zeros over the first `len` bytes of a file no name leads to any more;
/// another name for it keeps it whole.
pub(crate) fn wipe_unlinked(file: &File, len: usize) -> Result<()> {
    if file.metadata()?.nlink() == 0 {
        file.write_all_at(&vec![0u8; len], 0)?;
        file.sync_all()?;
    }
    Ok(())
}

fn write_new(dir: &OwnedFd, tmp: &str, owner: Option<(u32, u32)>, bytes: &[u8]) -> Result<()> {
    let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let fd = openat(dir, tmp, flags, FILE_MODE).with_context(|| format!("create {tmp}"))?;
    fchmod(&fd, FILE_MODE).with_context(|| format!("chmod {tmp}"))?;
    if let Some((uid, gid)) = owner {
        fchown(&fd, Some(Uid::from_raw(uid)), Some(Gid::from_raw(gid)))
            .with_context(|| format!("fchown {tmp}"))?;
    }
    let mut file = File::from(fd);
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_replaced_copy_is_wiped_unless_another_name_keeps_it() {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path();
        std::fs::write(at.join("a.json"), b"SECRET-A").unwrap();
        std::fs::write(at.join("b.json"), b"SECRET-B").unwrap();
        std::fs::hard_link(at.join("b.json"), at.join("b-kept.json")).unwrap();
        let mut before = File::open(at.join("a.json")).unwrap();
        let folder = open_dir(at).unwrap();
        for name in ["a.json", "b.json"] {
            replace_fd_file(&folder, name, 1024, None, OldCopy::Wipe, |old| {
                assert!(old.is_some_and(|o| o.starts_with(b"SECRET")));
                Ok(Some(b"{}".to_vec()))
            })
            .unwrap();
            assert_eq!(std::fs::read(at.join(name)).unwrap(), b"{}");
        }
        let mut old = Vec::new();
        before.read_to_end(&mut old).unwrap();
        assert_eq!(old, [0u8; 8], "the only copy of a's token is overwritten");
        assert_eq!(
            std::fs::read(at.join("b-kept.json")).unwrap(),
            b"SECRET-B",
            "another name for b keeps it whole"
        );
        let left: Vec<_> = std::fs::read_dir(at)
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(left.len(), 3, "no temp file left: {left:?}");
    }

    #[test]
    fn a_file_written_for_the_user_is_read_only_when_it_is_theirs_alone() {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path();
        std::fs::write(at.join("other"), b"{}").unwrap();
        let me = std::fs::metadata(at.join("other")).unwrap().uid();
        std::fs::hard_link(at.join("other"), at.join("config.json")).unwrap();
        let fd = open_dir_nofollow(at).unwrap();
        let keep = |old: Option<&[u8]>| Ok(old.map(<[u8]>::to_vec));
        let owner = Some((me, 0));
        assert!(
            update_fd_file(&fd, "config.json", 64, owner, keep).is_err(),
            "a second name"
        );
        std::fs::remove_file(at.join("other")).unwrap();
        assert!(update_fd_file(&fd, "config.json", 64, None, keep).is_ok());
    }
}
