//! Changes to one side's project folder, as both sides make them. A path from the
//! other side is checked before use: relative, plain names only, and no folder on the
//! way is a link, so nothing is ever written outside the project. Each change first
//! checks that the path still holds what the plan saw (`expect`).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt, symlink};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::ignore::TEMP_PREFIX;
use crate::recovery::Recovery;
use crate::scan::mtime_ns;
use crate::tree::{Entry, Hash};

#[path = "fsops_link.rs"]
mod link;

pub use link::link_stays_inside;

const FILE_MODE: u32 = 0o644;
const EXEC_MODE: u32 = 0o755;
/// Permission bits preserved on overwrite (strips setuid/setgid/sticky).
const PERM_BITS: u32 = 0o0777;

/// Removes `.~sync-*` files an interrupted write left in `dir` (not in ignored folders).
pub fn remove_leftovers(dir: &Path, ignore: &crate::ignore::Ignore) {
    let mut dirs = vec![dir.to_owned()];
    while let Some(d) = dirs.pop() {
        let Ok(entries) = fs::read_dir(&d) else { continue };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(kind) = e.file_type() else { continue };
            if name.starts_with(TEMP_PREFIX) && !kind.is_dir() {
                let _ = fs::remove_file(e.path());
            } else if kind.is_dir() && !ignore.skips(&name) {
                dirs.push(e.path());
            }
        }
    }
}

/// The refusal for a folder that still holds what was not to be removed.
pub const KEPT_FOLDER: &str = "kept: the folder still holds files that were not synced";

/// Why a change was not made; nothing was changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal(pub String);

impl From<io::Error> for Refusal {
    fn from(e: io::Error) -> Self {
        Self(e.to_string())
    }
}

type Result<T> = std::result::Result<T, Refusal>;

fn refuse<T>(why: impl Into<String>) -> Result<T> {
    Err(Refusal(why.into()))
}

/// One side's project folder.
#[derive(Debug, Clone)]
pub struct Root {
    dir: PathBuf,
    /// The Mac's side: everything written here came from the guest and is marked as
    /// downloaded (`com.apple.quarantine`), so Gatekeeper asks before anything runs.
    from_guest: bool,
    /// The Mac's side: a file a change removes or replaces goes here first.
    recovery: Option<Arc<Recovery>>,
}

/// Marks a path written from the guest's content, without following a link.
#[cfg(target_os = "macos")]
fn quarantine(path: &Path) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let value = format!("0081;{secs:08x};Anclav;");
    let _ = rustix::fs::lsetxattr(
        path,
        "com.apple.quarantine",
        value.as_bytes(),
        rustix::fs::XattrFlags::empty(),
    );
}

#[cfg(not(target_os = "macos"))]
fn quarantine(_: &Path) {}

fn system_time(ns: i64) -> SystemTime {
    UNIX_EPOCH + Duration::from_nanos(u64::try_from(ns).unwrap_or(0))
}

impl Root {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            from_guest: false,
            recovery: None,
        }
    }

    /// The Mac's folder: what is written here is marked as downloaded, and the
    /// files changes remove or replace are kept in `recovery`.
    pub fn host(dir: impl Into<PathBuf>, recovery: Recovery) -> Self {
        Self {
            dir: dir.into(),
            from_guest: true,
            recovery: Some(Arc::new(recovery)),
        }
    }

    /// Keeps the file at `full` before something takes its place (`expect` says a
    /// file is there); on the guest's side, nothing to do.
    fn keep_replaced(&self, full: &Path, rel: &str, expect: Option<&Entry>) -> Result<()> {
        match &self.recovery {
            Some(r) if matches!(expect, Some(Entry::File { .. })) => Ok(r.keep(full, rel)?),
            _ => Ok(()),
        }
    }

    fn mark(&self, path: &Path) {
        if self.from_guest {
            quarantine(path);
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The full path of `rel`, if it is a plain relative path whose folders are real
    /// folders (not links) as far as they exist.
    pub fn resolve(&self, rel: &str) -> Result<PathBuf> {
        let p = Path::new(rel);
        let plain = rel.split('/').all(|part| !matches!(part, "" | "." | ".."));
        if !plain || !p.components().all(|c| matches!(c, Component::Normal(_))) {
            return refuse(format!("not a plain relative path: {rel:?}"));
        }
        let mut dir = self.dir.clone();
        let mut parts = p.components().peekable();
        while let Some(part) = parts.next() {
            if parts.peek().is_none() {
                return Ok(dir.join(part));
            }
            dir.push(part);
            match dir.symlink_metadata() {
                Ok(m) if m.is_dir() => {}
                Ok(_) => return refuse(format!("{rel}: a folder on the way is not a folder")),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(dir)
    }

    /// What is at `full` now, compared without reading content.
    fn check(full: &Path, rel: &str, expect: Option<&Entry>) -> Result<()> {
        let now = match full.symlink_metadata() {
            Ok(m) => Some(m),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        let same = match (expect, &now) {
            (None, None) => true,
            (Some(Entry::Dir), Some(m)) => m.is_dir(),
            (Some(Entry::Symlink { target }), Some(m)) if m.is_symlink() => {
                fs::read_link(full).is_ok_and(|t| t.to_str() == Some(target))
            }
            (
                Some(Entry::File {
                    size, mtime_ns: t, ..
                }),
                Some(m),
            ) => m.is_file() && m.len() == *size && mtime_ns(m) == *t,
            _ => false,
        };
        if same {
            Ok(())
        } else {
            refuse(format!("{rel} changed since it was scanned"))
        }
    }

    /// Removes what is at `full` so something else can take its place. A folder only
    /// when empty: never recursively, so what the plan did not name (ignored files,
    /// files made after the scan) is never lost; such a folder stays and is reported.
    fn clear(&self, full: &Path, rel: &str) -> Result<()> {
        match full.symlink_metadata() {
            Ok(m) if m.is_dir() => match fs::remove_dir(full) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == io::ErrorKind::DirectoryNotEmpty => {
                    refuse(format!("{rel}: {KEPT_FOLDER}"))
                }
                Err(e) => Err(e.into()),
            },
            Ok(m) => match &self.recovery {
                Some(r) if m.is_file() => Ok(r.take(full, rel)?),
                _ => Ok(fs::remove_file(full)?),
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    /// The mode for a file written at `full`: an existing file keeps its own, with only
    /// the executable bits following `exec`; `None` for a new one (the umask decides).
    fn kept_mode(full: &Path, exec: bool) -> Option<u32> {
        let m = full.symlink_metadata().ok().filter(fs::Metadata::is_file)?;
        let mode = m.permissions().mode() & PERM_BITS;
        Some(if exec {
            mode | ((mode & 0o444) >> 2)
        } else {
            mode & !0o111
        })
    }

    fn temp_beside(full: &Path) -> PathBuf {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        full.with_file_name(format!("{TEMP_PREFIX}{}-{n}", std::process::id()))
    }

    /// Writes a file through `content` (which returns the content's hash, as the guest
    /// has it, and whether it arrived whole), then puts it in place.
    pub fn write_file(
        &self,
        rel: &str,
        exec: bool,
        mtime: i64,
        expect: Option<&Entry>,
        content: impl FnOnce(&mut File) -> io::Result<(Hash, bool)>,
    ) -> Result<Entry> {
        let full = &self.resolve(rel)?;
        let tmp = Self::temp_beside(full);
        let kept = Self::kept_mode(full, exec);
        let written = (|| {
            let mut f = OpenOptions::new()
                .write(true)
                .create_new(true)
                // Reduced by the umask, as any new file.
                .mode(if exec { EXEC_MODE } else { FILE_MODE })
                .open(&tmp)?;
            let (hash, whole) = content(&mut f)?;
            f.flush()?;
            if let Some(mode) = kept {
                f.set_permissions(fs::Permissions::from_mode(mode))?;
            }
            f.set_modified(system_time(mtime))?;
            drop(f);
            // Marked before it is in place: never an unmarked moment.
            self.mark(&tmp);
            Ok::<_, io::Error>((hash, whole, fs::metadata(&tmp)?))
        })();
        let finish = || -> Result<Entry> {
            let (hash, whole, meta) = written?;
            if !whole {
                return refuse(format!("{rel} changed while it was sent"));
            }
            Self::check(full, rel, expect)?;
            if expect.is_some_and(|e| !matches!(e, Entry::File { .. })) {
                self.clear(full, rel)?;
            }
            self.keep_replaced(full, rel, expect)?;
            fs::rename(&tmp, full)?;
            Ok(Entry::File {
                size: meta.len(),
                mtime_ns: mtime_ns(&meta),
                hash,
                exec,
            })
        };
        let result = finish();
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result
    }

    pub fn mkdir(&self, rel: &str, expect: Option<&Entry>) -> Result<Entry> {
        let full = self.resolve(rel)?;
        Self::check(&full, rel, expect)?;
        if expect != Some(&Entry::Dir) {
            self.clear(&full, rel)?;
            fs::DirBuilder::new().mode(EXEC_MODE).create(&full)?;
            self.mark(&full);
        }
        Ok(Entry::Dir)
    }

    pub fn symlink(&self, rel: &str, target: &str, expect: Option<&Entry>) -> Result<Entry> {
        if !link_stays_inside(rel, target) {
            return refuse(format!("{rel}: the link points outside the project"));
        }
        let full = self.resolve(rel)?;
        Self::check(&full, rel, expect)?;
        // Validate the entire symlink chain (including dangling targets) before
        // removing or renaming over an existing path.
        if !link::target_stays_inside_root(&self.dir, &full, target) {
            return refuse(format!("{rel}: the link leads outside the project"));
        }
        let tmp = Self::temp_beside(&full);
        symlink(target, &tmp)?;
        self.mark(&tmp);
        let cleared = if matches!(expect, Some(Entry::Dir)) {
            self.clear(&full, rel)
        } else {
            self.keep_replaced(&full, rel, expect)
        };
        if let Err(e) = cleared {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        if let Err(e) = fs::rename(&tmp, &full) {
            let _ = fs::remove_file(&tmp);
            return Err(e.into());
        }
        Ok(Entry::Symlink {
            target: target.to_owned(),
        })
    }

    /// Removing what is already gone (`NotFound` / `NotADirectory`) is done;
    /// permission errors, symlink traversal refusals, and I/O errors are propagated.
    pub fn remove(&self, rel: &str, expect: &Entry) -> Result<()> {
        let full = self.resolve(rel)?;
        match full.symlink_metadata() {
            Ok(_) => {}
            Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => {
                return Ok(());
            }
            Err(e) => return Err(e.into()),
        }
        Self::check(&full, rel, Some(expect))?;
        self.clear(&full, rel)
    }

    /// Moves `from` aside to `to`, which must not exist.
    pub fn rename(&self, from: &str, to: &str, expect: &Entry) -> Result<()> {
        let (src, dst) = (self.resolve(from)?, self.resolve(to)?);
        Self::check(&src, from, Some(expect))?;
        Self::check(&dst, to, None)?;
        Ok(fs::rename(src, dst)?)
    }

    /// Opens a file to send, refused when it no longer is what was scanned
    /// (`expect`; `None`: any file).
    pub fn open(&self, rel: &str, expect: Option<&Entry>) -> Result<(File, fs::Metadata)> {
        let full = self.resolve(rel)?;
        if expect.is_some() {
            Self::check(&full, rel, expect)?;
        }
        let f = OpenOptions::new()
            .read(true)
            // The file itself must not be a link (its folders are checked), nor block.
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&full)?;
        let meta = f.metadata()?;
        if !meta.is_file() {
            return refuse(format!("{rel} is not a file"));
        }
        Ok((f, meta))
    }

    /// Whether an open file is still the one scanned (size and time unchanged).
    pub fn unchanged(f: &File, before: &fs::Metadata) -> bool {
        f.metadata()
            .is_ok_and(|m| m.len() == before.len() && mtime_ns(&m) == mtime_ns(before))
    }
}

#[cfg(test)]
#[path = "fsops_tests.rs"]
mod tests;

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests fail by panicking")]
mod remove_tests {
    use super::*;

    #[test]
    fn remove_propagates_symlink_traversal_and_invalid_path_refusals() {
        let d = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("x"), b"keep").unwrap();
        symlink(outside.path(), d.path().join("out")).unwrap();
        let root = Root::new(d.path());
        assert!(root.remove("out/x", &Entry::Dir).is_err());
        assert!(root.remove("../escape", &Entry::Dir).is_err());
        assert!(outside.path().join("x").exists());
    }
}
