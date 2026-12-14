//! A transfer's child, started as the profile's user (ADR 0017).
//!
//! `files-out <path>` copies a regular file to stdout (a folder goes through
//! `tar` instead). `files-in <folder> <name> <overwrite>` takes frames on stdin
//! (a length as four bytes, little-endian, then that many bytes) into an
//! unnamed file in the folder, and names it only after an empty frame: a stream
//! cut short (the transfer cancelled, the agent gone) leaves nothing. It says
//! on stdout, as JSON lines, whether it could start and how it ended.

use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::path::Path;

use anclav_domain::{CHUNK_BYTES, EntryName, FileAnswer, FileRefusal, GuestPath, TRANSFER_MAX};
use rustix::fs::{AtFlags, CWD, Mode, OFlags, linkat, renameat, unlinkat};

use crate::files_user::{open_file, refusal};

pub const OUT_ARG: &str = "files-out";
pub const IN_ARG: &str = "files-in";
/// How long a frame's length is.
pub const FRAME_HEADER: usize = 4;
/// What a new file's mode is before the umask.
const NEW_FILE: u32 = 0o666;

/// `files-out`: the file's bytes, or a failed exit.
pub fn serve_out(path: &str) -> anyhow::Result<()> {
    let path = GuestPath::try_from(path)?;
    let mut file = open_file(Path::new(path.as_str())).map_err(anyhow::Error::from)?;
    io::copy(&mut file, &mut io::stdout().lock())?;
    Ok(())
}

/// `files-in`.
pub fn serve_in(folder: &str, name: &str, overwrite: &str) -> anyhow::Result<()> {
    let folder = GuestPath::try_from(folder)?;
    let name = EntryName::try_from(name)?;
    let to = folder.join(&name)?;
    let overwrite = overwrite == "1";
    let mut out = io::stdout().lock();
    let file = match start(&folder, &to, overwrite) {
        Ok(f) => f,
        Err(refused) => return say(&mut out, &Err(refused)),
    };
    say(&mut out, &Ok(FileAnswer::Done))?;
    let ended = match take(&file) {
        // Cut short: the unnamed file goes with this process.
        Ok(false) => return Ok(()),
        Ok(true) => file
            .sync_all()
            .map_err(|e| refusal(&e))
            .and_then(|()| name_it(&file, &folder, &to, overwrite)),
        Err(refused) => Err(refused),
    };
    say(&mut out, &ended.map(|()| FileAnswer::Done))
}

fn say(out: &mut impl Write, outcome: &Result<FileAnswer, FileRefusal>) -> anyhow::Result<()> {
    serde_json::to_writer(&mut *out, &outcome)?;
    out.write_all(b"\n")?;
    out.flush()?;
    Ok(())
}

fn start(folder: &GuestPath, to: &GuestPath, overwrite: bool) -> Result<File, FileRefusal> {
    if !overwrite && std::fs::symlink_metadata(to.as_str()).is_ok() {
        return Err(FileRefusal::Exists);
    }
    let flags = OFlags::TMPFILE | OFlags::WRONLY | OFlags::CLOEXEC;
    rustix::fs::open(folder.as_str(), flags, Mode::from_raw_mode(NEW_FILE))
        .map(File::from)
        .map_err(|e| refusal(&e.into()))
}

/// Copies the frames into `file`: true after the empty frame, false when the
/// stream ended before it.
fn take(mut file: &File) -> Result<bool, FileRefusal> {
    let mut input = io::stdin().lock();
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

/// Gives the unnamed file its name: refused when one is there, unless
/// `overwrite`, then put in its place in one rename (never over a folder).
fn name_it(file: &File, folder: &GuestPath, to: &GuestPath, overwrite: bool) -> Result<(), FileRefusal> {
    let fd = format!("/proc/self/fd/{}", file.as_raw_fd());
    if !overwrite {
        return linkat(CWD, &fd, CWD, to.as_str(), AtFlags::SYMLINK_FOLLOW).map_err(|e| refusal(&e.into()));
    }
    let temp =
        EntryName::try_from(format!(".upload-{}", std::process::id())).map_err(|_| FileRefusal::Failed)?;
    let temp = folder.join(&temp).map_err(|_| FileRefusal::Failed)?;
    linkat(CWD, &fd, CWD, temp.as_str(), AtFlags::SYMLINK_FOLLOW).map_err(|e| refusal(&e.into()))?;
    let replaced = match std::fs::symlink_metadata(to.as_str()) {
        Ok(m) if m.is_dir() => Err(FileRefusal::NotAFile),
        _ => renameat(CWD, temp.as_str(), CWD, to.as_str()).map_err(|e| refusal(&e.into())),
    };
    if replaced.is_err() {
        let _ = unlinkat(CWD, temp.as_str(), AtFlags::empty());
    }
    replaced
}
