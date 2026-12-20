//! Symlink-safe reads and writes inside the browser's screen folder (`VIEW_DIR`,
//! user-owned non-sticky tmpfs while `guest-agent` runs as root).
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by the Linux-only modules")
)]

use std::ffi::OsStr;
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::path::{Component, Path};

use anyhow::{Context, Result, bail};
use rustix::fs::{AtFlags, CWD, Mode, OFlags, fchmod, openat, unlinkat};
use rustix::io::Errno;

/// Opens `dir` pinned as a real directory without following a symlink at its
/// final component.
fn open_view_dir(dir: &Path) -> Result<OwnedFd> {
    openat(
        CWD,
        dir,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .with_context(|| format!("open view directory {}", dir.display()))
}

fn validate_single_name(name: &str) -> Result<()> {
    let mut parts = Path::new(name).components();
    let valid = matches!(parts.next(), Some(Component::Normal(_))) && parts.next().is_none();
    if !valid {
        bail!("expected single file name, got {name:?}");
    }
    Ok(())
}

fn split_view_path(path: &Path) -> Result<(&Path, &str)> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .with_context(|| format!("missing parent directory for {}", path.display()))?;
    let name = path
        .file_name()
        .and_then(OsStr::to_str)
        .with_context(|| format!("invalid file name for {}", path.display()))?;
    Ok((dir, name))
}

fn mode_from_bits(bits: u32) -> Mode {
    let mut mode = Mode::empty();
    for (bit, flag) in [
        (0o400, Mode::RUSR),
        (0o200, Mode::WUSR),
        (0o100, Mode::XUSR),
        (0o040, Mode::RGRP),
        (0o020, Mode::WGRP),
        (0o010, Mode::XGRP),
        (0o004, Mode::ROTH),
        (0o002, Mode::WOTH),
        (0o001, Mode::XOTH),
    ] {
        if bits & bit != 0 {
            mode |= flag;
        }
    }
    mode
}

/// Writes `bytes` to a fresh regular file `name` inside `dir` with `mode`.
/// Pins `dir` with `O_NOFOLLOW | O_DIRECTORY`, unlinks any prior entry first,
/// creates the replacement atomically with `O_CREAT | O_EXCL | O_NOFOLLOW`,
/// and applies `fchmod` on the open descriptor.
pub fn write_view_file(dir: &Path, name: &str, bytes: &[u8], mode: u32) -> Result<()> {
    validate_single_name(name)?;
    let dir_fd = open_view_dir(dir)?;
    match unlinkat(&dir_fd, name, AtFlags::empty()) {
        Ok(()) | Err(Errno::NOENT) => {}
        Err(e) => return Err(e).with_context(|| format!("unlink {name}")),
    }
    let file_mode = mode_from_bits(mode);
    let fd = openat(
        &dir_fd,
        name,
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        file_mode,
    )
    .with_context(|| format!("create {name}"))?;
    let mut file = File::from(fd);
    file.write_all(bytes).with_context(|| format!("write {name}"))?;
    fchmod(&file, file_mode).with_context(|| format!("chmod {name}"))?;
    Ok(())
}

/// Convenience wrapper around [`write_view_file`] taking a full file path inside
/// the view directory.
pub fn write_view_path(path: &Path, bytes: &[u8], mode: u32) -> Result<()> {
    let (dir, name) = split_view_path(path)?;
    write_view_file(dir, name, bytes, mode)
}

/// Reads a regular UTF-8 file `name` inside `dir` without following symlinks
/// at `dir` or `name`, never blocking on a FIFO (`O_NONBLOCK`), and bounding
/// the read to `max_bytes`.
pub fn read_view_file(dir: &Path, name: &str, max_bytes: u64) -> Result<String> {
    validate_single_name(name)?;
    let dir_fd = open_view_dir(dir)?;
    let fd = openat(
        &dir_fd,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .with_context(|| format!("open {name}"))?;
    let file = File::from(fd);
    let meta = file.metadata().with_context(|| format!("stat {name}"))?;
    if !meta.is_file() {
        bail!("{name} is not a regular file");
    }
    if meta.len() > max_bytes {
        bail!("{name} exceeds {max_bytes} bytes");
    }
    let mut bytes = Vec::new();
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .with_context(|| format!("read {name}"))?;
    if usize::try_from(max_bytes).is_ok_and(|limit| bytes.len() > limit) {
        bail!("{name} exceeds {max_bytes} bytes");
    }
    String::from_utf8(bytes).with_context(|| format!("{name} is not valid UTF-8"))
}

/// Convenience wrapper around [`read_view_file`] taking a full file path inside
/// the view directory.
pub fn read_view_path(path: &Path, max_bytes: u64) -> Result<String> {
    let (dir, name) = split_view_path(path)?;
    read_view_file(dir, name, max_bytes)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::process::Command;

    use super::*;

    #[test]
    fn write_view_file_unlinks_planted_symlink_without_modifying_target() {
        let view = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let target = outside.path().join("secret.conf");
        fs::write(&target, "untouched").unwrap();

        let fonts_conf = view.path().join("fonts.conf");
        symlink(&target, &fonts_conf).unwrap();

        write_view_file(view.path(), "fonts.conf", b"<fontconfig/>", 0o644).unwrap();

        assert_eq!(fs::read_to_string(&target).unwrap(), "untouched");
        let meta = fs::symlink_metadata(&fonts_conf).unwrap();
        assert!(meta.file_type().is_file());
        assert_eq!(meta.permissions().mode() & 0o777, 0o644);
        assert_eq!(fs::read_to_string(&fonts_conf).unwrap(), "<fontconfig/>");

        // A symlinked view directory itself is refused.
        let link_parent = tempfile::tempdir().unwrap();
        let linked_view = link_parent.path().join("view");
        symlink(outside.path(), &linked_view).unwrap();
        assert!(write_view_file(&linked_view, "fonts.conf", b"nope", 0o644).is_err());
        assert!(!outside.path().join("fonts.conf").exists());
    }

    #[test]
    fn read_view_file_rejects_symlinks_non_regular_files_and_oversized_files() {
        let view = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let target = outside.path().join("secret");
        fs::write(&target, "secret-data").unwrap();

        let bus = view.path().join("bus");
        symlink(&target, &bus).unwrap();
        assert!(read_view_file(view.path(), "bus", 4096).is_err());
        assert!(read_view_path(&bus, 4096).is_err());

        // A symlinked view directory is also rejected.
        let link_parent = tempfile::tempdir().unwrap();
        let linked_view = link_parent.path().join("view");
        symlink(outside.path(), &linked_view).unwrap();
        assert!(read_view_file(&linked_view, "secret", 4096).is_err());

        // A directory in place of the file is rejected.
        fs::create_dir(view.path().join("subdir")).unwrap();
        assert!(read_view_file(view.path(), "subdir", 4096).is_err());

        // A FIFO in place of the file returns an error immediately without blocking.
        let fifo = view.path().join("bus-fifo");
        if Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .is_ok_and(|s| s.success())
        {
            assert!(read_view_file(view.path(), "bus-fifo", 4096).is_err());
        }

        // An oversized regular file is rejected.
        fs::write(view.path().join("huge"), vec![b'a'; 4097]).unwrap();
        assert!(read_view_file(view.path(), "huge", 4096).is_err());

        // A normal regular bus file succeeds.
        fs::remove_file(&bus).unwrap();
        fs::write(&bus, "unix:path=/tmp/dbus-test\n").unwrap();
        assert_eq!(read_view_path(&bus, 4096).unwrap(), "unix:path=/tmp/dbus-test\n");
    }
}
