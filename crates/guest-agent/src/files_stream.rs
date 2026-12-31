//! A transfer's child, started as the profile's user (ADR 0017).
//!
//! `files-out <path>` copies a regular file to stdout (a folder goes through
//! `tar` instead). `files-in <folder> <name> <overwrite>` takes frames on stdin
//! (a length as four bytes, little-endian, then that many bytes) into a hidden
//! temporary regular file in the folder (`O_CREAT | O_EXCL | O_NOFOLLOW`), and
//! atomically renames it into place only after an empty frame: a stream cut
//! short (the transfer cancelled, an error) unlinks the temporary file on drop.
//! It says on stdout, as JSON lines, whether it could start and how it ended.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by the Linux-only modules")
)]

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::fd::OwnedFd;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use anclav_domain::{CHUNK_BYTES, EntryName, FileAnswer, FileRefusal, GuestPath, TRANSFER_MAX};
use rustix::fs::{AtFlags, Mode, OFlags, RenameFlags, open, openat, renameat, renameat_with, unlinkat};

use crate::files_user::{open_file, refusal};

pub const OUT_ARG: &str = "files-out";
pub const IN_ARG: &str = "files-in";
/// How long a frame's length is.
pub const FRAME_HEADER: usize = 4;
/// What a new file's mode is before the umask (`0o666`).
const NEW_FILE: Mode = Mode::RUSR
    .union(Mode::WUSR)
    .union(Mode::RGRP)
    .union(Mode::WGRP)
    .union(Mode::ROTH)
    .union(Mode::WOTH);
const TEMP_ATTEMPTS: usize = 64;
static NEXT_SEQ: AtomicU64 = AtomicU64::new(0);

/// A hidden temporary upload file inside the destination directory; unlinked on
/// drop unless atomically moved into its final name.
struct TempUpload {
    dir: OwnedFd,
    name: String,
    file: File,
    armed: bool,
}

impl TempUpload {
    /// Syncs and atomically moves the temporary file into `target`: refused
    /// when an entry is already there unless `overwrite` (never over a folder).
    fn finish(mut self, to: &GuestPath, target: &EntryName, overwrite: bool) -> Result<(), FileRefusal> {
        self.file.sync_all().map_err(|e| refusal(&e))?;
        let moved = if overwrite {
            if fs::symlink_metadata(to.as_str()).is_ok_and(|m| m.is_dir()) {
                return Err(FileRefusal::NotAFile);
            }
            renameat(&self.dir, &self.name, &self.dir, target.as_str())
        } else {
            renameat_with(
                &self.dir,
                &self.name,
                &self.dir,
                target.as_str(),
                RenameFlags::NOREPLACE,
            )
        };
        moved.map_err(|e| refusal(&e.into()))?;
        self.armed = false;
        Ok(())
    }
}

impl Drop for TempUpload {
    fn drop(&mut self) {
        if self.armed {
            let _ = unlinkat(&self.dir, &self.name, AtFlags::empty());
        }
    }
}

/// `files-out`: the file's bytes, or a failed exit.
pub fn serve_out(path: &str) -> anyhow::Result<()> {
    let path = GuestPath::try_from(path)?;
    let mut file = open_file(Path::new(path.as_str())).map_err(anyhow::Error::from)?;
    io::copy(&mut file, &mut io::stdout().lock())?;
    Ok(())
}

/// `files-in`.
pub fn serve_in(folder: &str, name: &str, overwrite: &str) -> anyhow::Result<()> {
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    serve_in_io(folder, name, overwrite, &mut input, &mut out)
}

fn serve_in_io(
    folder: &str,
    name: &str,
    overwrite: &str,
    input: &mut impl Read,
    out: &mut impl Write,
) -> anyhow::Result<()> {
    let folder = GuestPath::try_from(folder)?;
    let name = EntryName::try_from(name)?;
    let to = folder.join(&name)?;
    let overwrite = overwrite == "1";
    let upload = match start(&folder, &to, overwrite) {
        Ok(u) => u,
        Err(refused) => return say(out, &Err(refused)),
    };
    say(out, &Ok(FileAnswer::Done))?;
    let ended = match take(&upload.file, input) {
        // Cut short: the drop guard unlinks the hidden temp file.
        Ok(false) => return Ok(()),
        Ok(true) => upload.finish(&to, &name, overwrite),
        Err(refused) => Err(refused),
    };
    say(out, &ended.map(|()| FileAnswer::Done))
}

fn say(out: &mut impl Write, outcome: &Result<FileAnswer, FileRefusal>) -> anyhow::Result<()> {
    serde_json::to_writer(&mut *out, &outcome)?;
    out.write_all(b"\n")?;
    out.flush()?;
    Ok(())
}

fn start(folder: &GuestPath, to: &GuestPath, overwrite: bool) -> Result<TempUpload, FileRefusal> {
    start_with_seq(folder, to, overwrite, &NEXT_SEQ)
}

fn start_with_seq(
    folder: &GuestPath,
    to: &GuestPath,
    overwrite: bool,
    counter: &AtomicU64,
) -> Result<TempUpload, FileRefusal> {
    if !overwrite && fs::symlink_metadata(to.as_str()).is_ok() {
        return Err(FileRefusal::Exists);
    }
    let dir = open(
        folder.as_str(),
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|e| refusal(&e.into()))?;
    let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let pid = std::process::id();
    for _ in 0..TEMP_ATTEMPTS {
        let seq = counter.fetch_add(1, Ordering::Relaxed);
        let name = format!(".upload-{pid}-{seq}");
        match openat(&dir, &name, flags, NEW_FILE) {
            Ok(fd) => {
                return Ok(TempUpload {
                    dir,
                    name,
                    file: File::from(fd),
                    armed: true,
                });
            }
            Err(rustix::io::Errno::EXIST) => {}
            Err(e) => return Err(refusal(&e.into())),
        }
    }
    Err(FileRefusal::Failed)
}

/// Copies the frames into `file`: true after the empty frame, false when the
/// stream ended before it.
fn take(mut file: &File, input: &mut impl Read) -> Result<bool, FileRefusal> {
    let mut buf = vec![0; CHUNK_BYTES];
    let mut total = 0u64;
    loop {
        let mut header = [0u8; FRAME_HEADER];
        if input.read_exact(&mut header).is_err() {
            return Ok(false);
        }
        let len = u32::from_le_bytes(header) as usize;
        if len == 0 {
            return Ok(true);
        }
        total += len as u64;
        if len > CHUNK_BYTES || total > TRANSFER_MAX {
            return Err(FileRefusal::TooLarge);
        }
        if input.read_exact(&mut buf[..len]).is_err() {
            return Ok(false);
        }
        file.write_all(&buf[..len]).map_err(|e| refusal(&e))?;
    }
}

#[cfg(test)]
#[path = "files_stream_tests.rs"]
mod tests;
