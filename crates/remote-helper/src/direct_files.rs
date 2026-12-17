//! Host-user filesystem operations for `DirectHost` VPS workspaces (ADR 0032),
//! speaking the exact same `FileAsk` / `FileAnswer` wire contract as `guest-agent`.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use anclav_domain::{
    Bytes, CHUNK_BYTES, Entry, EntryKind, EntryName, FileAnswer, FileAsk, FileRefusal, GuestPath, LIST_MAX,
    Listing, TMP_PATH, TRANSFERS_MAX,
};
use rustix::fs::{CWD, RenameFlags, renameat_with};

pub(crate) struct DirectFiles {
    home: PathBuf,
    next_id: u64,
    downloads: HashMap<u64, File>,
    uploads: HashMap<u64, PendingUpload>,
}

struct PendingUpload {
    tmp: PathBuf,
    target: PathBuf,
    overwrite: bool,
    file: File,
}

impl DirectFiles {
    pub(crate) fn new(home: PathBuf) -> Self {
        Self {
            home,
            next_id: 1,
            downloads: HashMap::new(),
            uploads: HashMap::new(),
        }
    }

    pub(crate) fn handle(&mut self, ask: FileAsk) -> Result<FileAnswer, FileRefusal> {
        match ask {
            FileAsk::Home => {
                let s = self.home.to_string_lossy().into_owned();
                let path = GuestPath::try_from(s).map_err(|_| FileRefusal::Failed)?;
                Ok(FileAnswer::Home { path })
            }
            FileAsk::List { path } => list_dir(Path::new(path.as_str())),
            FileAsk::Peek { path, offset } => peek_file(Path::new(path.as_str()), offset),
            FileAsk::MakeFolder { path } => {
                fs::create_dir(Path::new(path.as_str())).map_err(refusal)?;
                Ok(FileAnswer::Done)
            }
            FileAsk::Rename { path, to } => {
                self.refuse_protected(&path)?;
                rename_entry(Path::new(path.as_str()), &to)
            }
            FileAsk::Move { path, to } => {
                self.refuse_protected(&path)?;
                self.refuse_protected(&to)?;
                move_entry(Path::new(path.as_str()), Path::new(to.as_str()))
            }
            FileAsk::Delete { path } => {
                self.refuse_protected(&path)?;
                delete_entry(Path::new(path.as_str()))
            }
            FileAsk::Download { path } => self.open_download(Path::new(path.as_str())),
            FileAsk::Upload {
                folder,
                name,
                overwrite,
            } => self.open_upload(Path::new(folder.as_str()), &name, overwrite),
            FileAsk::Read { transfer } => self.read_chunk(transfer),
            FileAsk::Write { transfer, bytes } => self.write_chunk(transfer, &bytes.0),
            FileAsk::Finish { transfer } => self.finish_upload(transfer),
            FileAsk::Cancel { transfer } => {
                self.downloads.remove(&transfer);
                if let Some(up) = self.uploads.remove(&transfer) {
                    let _ = fs::remove_file(&up.tmp);
                }
                Ok(FileAnswer::Done)
            }
        }
    }

    /// `/`, `/tmp` and the home are never renamed, moved or deleted, as in the
    /// guest agent. A home that is no machine path leaves `/` and `/tmp`.
    fn refuse_protected(&self, path: &GuestPath) -> Result<(), FileRefusal> {
        let protected = match self.home.to_str().map(GuestPath::try_from) {
            Some(Ok(home)) => path.is_protected_root(&home),
            _ => path.is_root() || path.as_str() == TMP_PATH,
        };
        if protected {
            return Err(FileRefusal::Denied);
        }
        Ok(())
    }

    fn alloc_id(&mut self) -> Result<u64, FileRefusal> {
        if self.downloads.len() + self.uploads.len() >= TRANSFERS_MAX {
            return Err(FileRefusal::Busy);
        }
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        Ok(id)
    }

    fn open_download(&mut self, path: &Path) -> Result<FileAnswer, FileRefusal> {
        let meta = fs::metadata(path).map_err(refusal)?;
        if !meta.is_file() {
            return Err(FileRefusal::NotAFile);
        }
        let file = File::open(path).map_err(refusal)?;
        let id = self.alloc_id()?;
        self.downloads.insert(id, file);
        Ok(FileAnswer::Opened {
            transfer: id,
            size: Some(meta.len()),
        })
    }

    fn open_upload(
        &mut self,
        folder: &Path,
        name: &EntryName,
        overwrite: bool,
    ) -> Result<FileAnswer, FileRefusal> {
        let meta = fs::metadata(folder).map_err(refusal)?;
        if !meta.is_dir() {
            return Err(FileRefusal::NotAFolder);
        }
        let target = folder.join(name.as_str());
        if !overwrite && fs::symlink_metadata(&target).is_ok() {
            return Err(FileRefusal::Exists);
        }
        let id = self.alloc_id()?;
        let tmp = folder.join(format!(".anclav-upload-{id}.tmp"));
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)
            .map_err(refusal)?;
        self.uploads.insert(
            id,
            PendingUpload {
                tmp,
                target,
                overwrite,
                file,
            },
        );
        Ok(FileAnswer::Opened {
            transfer: id,
            size: None,
        })
    }

    fn read_chunk(&mut self, id: u64) -> Result<FileAnswer, FileRefusal> {
        let Some(file) = self.downloads.get_mut(&id) else {
            return Err(FileRefusal::NoTransfer);
        };
        let mut buf = vec![0u8; CHUNK_BYTES];
        let n = file.read(&mut buf).map_err(refusal)?;
        buf.truncate(n);
        let end = n == 0;
        if end {
            self.downloads.remove(&id);
        }
        Ok(FileAnswer::Chunk {
            bytes: Bytes(buf),
            end,
        })
    }

    fn write_chunk(&mut self, id: u64, data: &[u8]) -> Result<FileAnswer, FileRefusal> {
        let Some(up) = self.uploads.get_mut(&id) else {
            return Err(FileRefusal::NoTransfer);
        };
        up.file.write_all(data).map_err(refusal)?;
        Ok(FileAnswer::Done)
    }

    fn finish_upload(&mut self, id: u64) -> Result<FileAnswer, FileRefusal> {
        let Some(mut up) = self.uploads.remove(&id) else {
            return Err(FileRefusal::NoTransfer);
        };
        let _ = up.file.flush();
        drop(up.file);
        if !up.overwrite && fs::symlink_metadata(&up.target).is_ok() {
            let _ = fs::remove_file(&up.tmp);
            return Err(FileRefusal::Exists);
        }
        if let Err(err) = fs::rename(&up.tmp, &up.target) {
            let _ = fs::remove_file(&up.tmp);
            return Err(refusal(err));
        }
        Ok(FileAnswer::Done)
    }
}

fn list_dir(path: &Path) -> Result<FileAnswer, FileRefusal> {
    let meta = fs::metadata(path).map_err(refusal)?;
    if !meta.is_dir() {
        return Err(FileRefusal::NotAFolder);
    }
    let mut listing = Listing::default();
    for raw in fs::read_dir(path).map_err(refusal)? {
        let Ok(item) = raw else { continue };
        let Ok(name_str) = item.file_name().into_string() else {
            listing.unnamed += 1;
            continue;
        };
        let Ok(name) = EntryName::try_from(name_str) else {
            listing.unnamed += 1;
            continue;
        };
        if listing.entries.len() >= LIST_MAX {
            listing.more += 1;
            continue;
        }
        let Ok(sym) = fs::symlink_metadata(item.path()) else {
            continue;
        };
        let link = sym.file_type().is_symlink();
        let target_meta = if link {
            fs::metadata(item.path()).ok()
        } else {
            Some(sym)
        };
        let (kind, size, modified) = match target_meta {
            Some(m) => {
                let kind = if m.is_dir() {
                    EntryKind::Folder
                } else if m.is_file() {
                    EntryKind::File
                } else {
                    EntryKind::Other
                };
                let modified = m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .and_then(|d| i64::try_from(d.as_secs()).ok());
                (kind, if m.is_file() { m.len() } else { 0 }, modified)
            }
            None => (EntryKind::Other, 0, None),
        };
        listing.entries.push(Entry {
            name,
            kind,
            link,
            size,
            modified,
        });
    }
    listing.entries.sort_by(|a, b| {
        let rank = |k: EntryKind| match k {
            EntryKind::Folder => 0u8,
            EntryKind::File => 1,
            EntryKind::Other => 2,
        };
        rank(a.kind)
            .cmp(&rank(b.kind))
            .then_with(|| a.name.as_str().cmp(b.name.as_str()))
    });
    Ok(FileAnswer::Listing { listing })
}

fn peek_file(path: &Path, offset: u64) -> Result<FileAnswer, FileRefusal> {
    let meta = fs::metadata(path).map_err(refusal)?;
    if !meta.is_file() {
        return Err(FileRefusal::NotAFile);
    }
    let mut file = File::open(path).map_err(refusal)?;
    if offset > 0 {
        file.seek(SeekFrom::Start(offset)).map_err(refusal)?;
    }
    let mut buf = vec![0u8; CHUNK_BYTES];
    let n = file.read(&mut buf).map_err(refusal)?;
    buf.truncate(n);
    Ok(FileAnswer::Peeked {
        bytes: Bytes(buf),
        size: meta.len(),
    })
}

fn rename_entry(path: &Path, to: &EntryName) -> Result<FileAnswer, FileRefusal> {
    let Some(parent) = path.parent() else {
        return Err(FileRefusal::Denied);
    };
    rename_new(path, &parent.join(to.as_str()))
}

/// Moves `path` to `to` in another folder; never over an entry, never into itself.
fn move_entry(path: &Path, to: &Path) -> Result<FileAnswer, FileRefusal> {
    if to.starts_with(path) {
        return Err(FileRefusal::Denied);
    }
    rename_new(path, to)
}

/// `path` renamed to `to` in one step that fails when `to` is there: nothing
/// made at `to` meanwhile (an empty folder included) is ever replaced.
fn rename_new(path: &Path, to: &Path) -> Result<FileAnswer, FileRefusal> {
    renameat_with(CWD, path, CWD, to, RenameFlags::NOREPLACE).map_err(|e| refusal(e.into()))?;
    Ok(FileAnswer::Done)
}

fn delete_entry(path: &Path) -> Result<FileAnswer, FileRefusal> {
    let meta = fs::symlink_metadata(path).map_err(refusal)?;
    if meta.is_dir() {
        fs::remove_dir_all(path).map_err(refusal)?;
    } else {
        fs::remove_file(path).map_err(refusal)?;
    }
    Ok(FileAnswer::Done)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "used directly as Result::map_err callback"
)]
fn refusal(e: io::Error) -> FileRefusal {
    match e.kind() {
        ErrorKind::NotFound => FileRefusal::NotFound,
        ErrorKind::PermissionDenied => FileRefusal::Denied,
        ErrorKind::AlreadyExists => FileRefusal::Exists,
        ErrorKind::NotADirectory => FileRefusal::NotAFolder,
        _ => FileRefusal::Failed,
    }
}

#[cfg(test)]
#[path = "direct_files_tests.rs"]
mod tests;
