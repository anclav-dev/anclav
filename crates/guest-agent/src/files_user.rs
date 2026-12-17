//! The machine's files as its user sees them (ADR 0017): this binary started as
//! the profile's user by the agent, once per ask. It reads the ask (JSON) on
//! stdin and writes its outcome (JSON) on stdout; the machine's own permissions
//! decide what it may do. Streams of a transfer are in `files_stream`.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by the Linux-only modules")
)]

use std::cmp::Ordering;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{FileExt, MetadataExt, OpenOptionsExt};
use std::path::Path;

use anclav_domain::{
    Bytes, CHUNK_BYTES, Entry, EntryKind, EntryName, FileAnswer, FileAsk, FileRefusal, GuestPath, LIST_MAX,
    Listing, TMP_PATH,
};
use rustix::fs::{CWD, OFlags, RenameFlags, renameat_with};

/// The argument that makes this binary answer one ask about files.
pub const FILES_ARG: &str = "files";
/// The longest ask read: a path and a name.
const ASK_MAX: u64 = 16 * 1024;

/// The child's side: one ask on stdin, its outcome on stdout.
pub fn serve() -> anyhow::Result<()> {
    let mut line = Vec::new();
    io::stdin().take(ASK_MAX).read_to_end(&mut line)?;
    let home = std::env::var("HOME")
        .ok()
        .and_then(|h| GuestPath::try_from(h).ok());
    let outcome = match serde_json::from_slice::<FileAsk>(&line) {
        Ok(ask) => answer_with_home(ask, home.as_ref()),
        Err(_) => Err(FileRefusal::Failed),
    };
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, &outcome)?;
    out.flush()?;
    Ok(())
}

fn is_protected(path: &GuestPath, home: Option<&GuestPath>) -> bool {
    home.map_or_else(
        || path.is_root() || path.as_str() == TMP_PATH,
        |h| path.is_protected_root(h),
    )
}

fn answer_with_home(ask: FileAsk, home: Option<&GuestPath>) -> Result<FileAnswer, FileRefusal> {
    match ask {
        FileAsk::List { path } => {
            list(Path::new(path.as_str())).map(|listing| FileAnswer::Listing { listing })
        }
        FileAsk::Peek { path, offset } => peek(Path::new(path.as_str()), offset),
        FileAsk::MakeFolder { path } => done(fs::create_dir(path.as_str())),
        FileAsk::Rename { path, to } => {
            if is_protected(&path, home) {
                return Err(FileRefusal::Denied);
            }
            let parent = path.parent().ok_or(FileRefusal::Denied)?;
            let to = parent.join(&to).map_err(|_| FileRefusal::Failed)?;
            done(
                renameat_with(CWD, path.as_str(), CWD, to.as_str(), RenameFlags::NOREPLACE)
                    .map_err(Into::into),
            )
        }
        FileAsk::Move { path, to } => {
            if is_protected(&path, home) || is_protected(&to, home) {
                return Err(FileRefusal::Denied);
            }
            // A folder into itself would vanish from every path that leads to it.
            if to.as_str().starts_with(&format!("{}/", path.as_str())) {
                return Err(FileRefusal::Denied);
            }
            done(
                renameat_with(CWD, path.as_str(), CWD, to.as_str(), RenameFlags::NOREPLACE)
                    .map_err(Into::into),
            )
        }
        FileAsk::Delete { path } => {
            if is_protected(&path, home) {
                return Err(FileRefusal::Denied);
            }
            let p = Path::new(path.as_str());
            // A link goes, never what it leads to.
            let meta = fs::symlink_metadata(p).map_err(|e| refusal(&e))?;
            done(if meta.is_dir() {
                fs::remove_dir_all(p)
            } else {
                fs::remove_file(p)
            })
        }
        // What a download of it would carry: a file's size, or a folder (none).
        FileAsk::Download { path } => {
            let meta = fs::metadata(path.as_str()).map_err(|e| refusal(&e))?;
            let size = if meta.is_file() {
                Some(meta.len())
            } else if meta.is_dir() {
                None
            } else {
                return Err(FileRefusal::NotAFile);
            };
            Ok(FileAnswer::Opened { transfer: 0, size })
        }
        FileAsk::Home
        | FileAsk::Upload { .. }
        | FileAsk::Read { .. }
        | FileAsk::Write { .. }
        | FileAsk::Finish { .. }
        | FileAsk::Cancel { .. } => Err(FileRefusal::Failed),
    }
}

fn done(r: io::Result<()>) -> Result<FileAnswer, FileRefusal> {
    r.map(|()| FileAnswer::Done).map_err(|e| refusal(&e))
}

/// A regular file, opened without waiting on a FIFO or a device.
pub fn open_file(path: &Path) -> Result<File, FileRefusal> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags((OFlags::NONBLOCK | OFlags::NOCTTY).bits().cast_signed())
        .open(path)
        .map_err(|e| refusal(&e))?;
    if !file.metadata().map_err(|e| refusal(&e))?.is_file() {
        return Err(FileRefusal::NotAFile);
    }
    Ok(file)
}

fn peek(path: &Path, offset: u64) -> Result<FileAnswer, FileRefusal> {
    let file = open_file(path)?;
    let size = file.metadata().map_err(|e| refusal(&e))?.len();
    let mut bytes = vec![0; CHUNK_BYTES];
    let mut have = 0;
    while have < bytes.len() {
        match file.read_at(&mut bytes[have..], offset.saturating_add(have as u64)) {
            Ok(0) => break,
            Ok(n) => have += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(refusal(&e)),
        }
    }
    bytes.truncate(have);
    // Pseudo-filesystems such as /proc report st_size == 0 even when bytes are read.
    let size = size.max(offset.saturating_add(have as u64));
    Ok(FileAnswer::Peeked {
        bytes: Bytes(bytes),
        size,
    })
}

fn list(path: &Path) -> Result<Listing, FileRefusal> {
    let mut listing = Listing::default();
    for item in fs::read_dir(path).map_err(|e| refusal(&e))? {
        let Ok(item) = item else { continue };
        let Some(name) = item
            .file_name()
            .to_str()
            .and_then(|n| EntryName::try_from(n).ok())
        else {
            listing.unnamed += 1;
            continue;
        };
        if listing.entries.len() >= LIST_MAX {
            listing.more += 1;
            continue;
        }
        let Ok(own) = item.metadata() else { continue };
        let link = own.is_symlink();
        // A link is what it leads to; one that leads nowhere is other.
        let meta = if link {
            fs::metadata(item.path()).ok()
        } else {
            Some(own)
        };
        listing.entries.push(entry(name, link, meta.as_ref()));
    }
    listing.entries.sort_by(order);
    Ok(listing)
}

fn entry(name: EntryName, link: bool, meta: Option<&Metadata>) -> Entry {
    let kind = match meta {
        Some(m) if m.is_dir() => EntryKind::Folder,
        Some(m) if m.is_file() => EntryKind::File,
        _ => EntryKind::Other,
    };
    Entry {
        name,
        kind,
        link,
        size: meta.map_or(0, Metadata::len),
        modified: meta.map(MetadataExt::mtime),
    }
}

/// Folders first, then by name.
fn order(a: &Entry, b: &Entry) -> Ordering {
    let folder = |e: &Entry| e.kind != EntryKind::Folder;
    folder(a).cmp(&folder(b)).then_with(|| a.name.cmp(&b.name))
}

/// Why the machine refused, as the page tells it.
pub fn refusal(e: &io::Error) -> FileRefusal {
    match e.kind() {
        io::ErrorKind::NotFound => FileRefusal::NotFound,
        io::ErrorKind::PermissionDenied => FileRefusal::Denied,
        io::ErrorKind::AlreadyExists | io::ErrorKind::DirectoryNotEmpty => FileRefusal::Exists,
        io::ErrorKind::NotADirectory => FileRefusal::NotAFolder,
        io::ErrorKind::IsADirectory => FileRefusal::NotAFile,
        _ => FileRefusal::Failed,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::*;

    fn answer(ask: FileAsk) -> Result<FileAnswer, FileRefusal> {
        answer_with_home(ask, None)
    }

    fn path(p: &Path) -> GuestPath {
        GuestPath::try_from(p.to_str().unwrap()).unwrap()
    }

    #[test]
    fn a_listing_shows_folders_first_and_links_as_what_they_lead_to() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("b.txt"), "bb").unwrap();
        fs::create_dir(dir.path().join("z")).unwrap();
        std::os::unix::fs::symlink("z", dir.path().join("a-link")).unwrap();
        std::os::unix::fs::symlink("nowhere", dir.path().join("broken")).unwrap();
        fs::write(dir.path().join("odd\n\u{202e}"), "").unwrap();
        let FileAnswer::Listing { listing } = answer(FileAsk::List {
            path: path(dir.path()),
        })
        .unwrap() else {
            unreachable!()
        };
        let names: Vec<_> = listing.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["a-link", "z", "b.txt", "broken", "odd\n\u{202e}"]);
        assert!(listing.entries[0].link && listing.entries[0].kind == EntryKind::Folder);
        assert_eq!(listing.entries[3].kind, EntryKind::Other);
        assert_eq!(listing.entries[2].size, 2);
    }

    #[test]
    fn renames_never_replace_and_deletes_never_follow() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("keep"), "k").unwrap();
        fs::write(dir.path().join("a"), "a").unwrap();
        fs::write(dir.path().join("b"), "b").unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("l")).unwrap();
        let to = EntryName::try_from("b").unwrap();
        let ask = FileAsk::Rename {
            path: path(&dir.path().join("a")),
            to,
        };
        assert_eq!(answer(ask), Err(FileRefusal::Exists));
        assert_eq!(
            answer(FileAsk::Delete {
                path: path(&dir.path().join("l"))
            }),
            Ok(FileAnswer::Done)
        );
        assert!(
            outside.path().join("keep").exists(),
            "the link went, not its folder"
        );
    }

    #[test]
    fn a_move_goes_to_another_folder_never_replaces_and_never_into_itself() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("src/app")).unwrap();
        fs::write(dir.path().join("src/app/main.rs"), "fn main() {}").unwrap();
        fs::create_dir_all(dir.path().join("work/taken")).unwrap();
        let mv = |from: &str, to: &str| {
            answer(FileAsk::Move {
                path: path(&dir.path().join(from)),
                to: path(&dir.path().join(to)),
            })
        };
        assert_eq!(mv("src/app", "work/taken"), Err(FileRefusal::Exists));
        assert_eq!(mv("src/app", "src/app/inner"), Err(FileRefusal::Denied));
        assert_eq!(mv("src/app", "work/app"), Ok(FileAnswer::Done));
        assert!(dir.path().join("work/app/main.rs").exists());
        assert!(!dir.path().join("src/app").exists());
    }

    #[test]
    fn a_fifo_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let fifo = dir.path().join("f");
        let made = std::process::Command::new("mkfifo").arg(&fifo).status().unwrap();
        assert!(made.success());
        let ask = FileAsk::Peek {
            path: path(&fifo),
            offset: 0,
        };
        assert_eq!(answer(ask), Err(FileRefusal::NotAFile));
    }

    #[test]
    fn protected_roots_cannot_be_deleted_or_renamed() {
        let home = GuestPath::try_from("/home/dev").unwrap();
        let to = EntryName::try_from("moved").unwrap();
        for target in [GuestPath::root(), GuestPath::tmp(), home.clone()] {
            assert_eq!(
                answer_with_home(FileAsk::Delete { path: target.clone() }, Some(&home)),
                Err(FileRefusal::Denied),
                "delete of {} must be refused",
                target.as_str()
            );
            assert_eq!(
                answer_with_home(
                    FileAsk::Rename {
                        path: target.clone(),
                        to: to.clone(),
                    },
                    Some(&home),
                ),
                Err(FileRefusal::Denied),
                "rename of {} must be refused",
                target.as_str()
            );
        }
    }
}
