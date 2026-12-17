//! The single lines `anclav` adds to the person's own files on a `DirectHost` VPS
//! (ADR 0032): a tagged source line in `~/.bashrc` / `~/.profile` and the
//! profile's tagged key in `~/.ssh/authorized_keys`. Everything else in those
//! files is the person's and is kept byte for byte: a file that cannot be read
//! is never taken for an empty one, and a rewrite replaces the file whole
//! (written beside it, then renamed) so a crash never leaves it cut short.

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::machine::private_dir;

/// What a new `authorized_keys` gets; an existing file keeps its own mode.
const PRIVATE_FILE: u32 = 0o600;
const AUTH_KEY_TAG: &str = "# anclav-direct-key:";

/// Ensures the profile's own SSH public key is in `~/.ssh/authorized_keys` under
/// `# anclav-direct-key:<id>`, so Terminal, Cursor and VS Code log in over the
/// forwarded `ssh.sock` without the server's own key. Every other line stays as
/// it is; nothing is written when the line is there already. Refuses (and
/// changes nothing) when the file cannot be read, is a link or is not owned by
/// the owner of `~/.ssh`.
pub fn install_authorized_key(home: &Path, id: &str, pubkey: &str) -> Result<()> {
    let trimmed = pubkey.trim();
    if trimmed.is_empty() || trimmed.contains('\n') || trimmed.contains('\r') {
        return Ok(());
    }
    let ssh_dir = home.join(".ssh");
    private_dir(&ssh_dir)?;
    let path = ssh_dir.join("authorized_keys");
    let marker = format!("{AUTH_KEY_TAG}{id}");
    let line = format!("{trimmed} {marker}");
    let Some(existing) = read_own_regular(&path, fs::metadata(&ssh_dir)?.uid())? else {
        return replace_atomic(&path, format!("{line}\n").as_bytes(), PRIVATE_FILE);
    };
    let tagged: Vec<&[u8]> = lines(&existing.0).filter(|l| is_tagged(l, &marker)).collect();
    if tagged == [line.as_bytes()] {
        return Ok(());
    }
    let mut body = without_tagged(&existing.0, &marker);
    body.extend_from_slice(line.as_bytes());
    body.push(b'\n');
    replace_atomic(&path, &body, existing.1)
}

/// Removes the profile's tagged key from `~/.ssh/authorized_keys`.
pub(crate) fn forget_authorized_key(home: &Path, id: &str) {
    strip_tagged_line(&home.join(".ssh/authorized_keys"), &format!("{AUTH_KEY_TAG}{id}"));
}

/// Adds `line` (tagged with `marker`) at the end of `path` unless it is there;
/// appending never touches what the file holds. A file that cannot be read is
/// left alone.
pub(crate) fn append_tagged_line(path: &Path, marker: &str, line: &str) {
    let existing = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => Vec::new(),
        Err(_) => return,
    };
    if lines(&existing).any(|l| is_tagged(l, marker)) {
        return;
    }
    let mut add = Vec::new();
    if existing.last().is_some_and(|&b| b != b'\n') {
        add.push(b'\n');
    }
    add.extend_from_slice(line.as_bytes());
    if let Ok(mut file) = OpenOptions::new()
        .append(true)
        .create(true)
        .mode(PRIVATE_FILE)
        .open(path)
    {
        let _ = file.write_all(&add);
    }
}

/// Removes the lines tagged with `marker` from `path`, keeping every other byte
/// and the file's mode. A link (a dotfiles manager's) is followed and its target
/// rewritten, so the link stays.
pub(crate) fn strip_tagged_line(path: &Path, marker: &str) {
    let Ok(target) = fs::canonicalize(path) else {
        return;
    };
    let Ok(content) = fs::read(&target) else {
        return;
    };
    if !lines(&content).any(|l| is_tagged(l, marker)) {
        return;
    }
    let Ok(meta) = fs::metadata(&target) else {
        return;
    };
    let mode = meta.permissions().mode() & 0o7777;
    let _ = replace_atomic(&target, &without_tagged(&content, marker), mode);
}

/// The file's bytes and mode; `None` when there is none. Anything that is not a
/// regular file owned by `owner`, or cannot be read, is an error.
fn read_own_regular(path: &Path, owner: u32) -> Result<Option<(Vec<u8>, u32)>> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("inspect {}", path.display())),
    };
    if !meta.file_type().is_file() {
        bail!("refusing {}: not a regular file", path.display());
    }
    if meta.uid() != owner {
        bail!("refusing {}: owned by another user", path.display());
    }
    let bytes = fs::read(path).with_context(|| format!("read {}", path.display()))?;
    Ok(Some((bytes, meta.permissions().mode() & 0o7777)))
}

/// `content` without the lines holding `marker`, each kept line ending in `\n`.
fn without_tagged(content: &[u8], marker: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(content.len());
    for line in lines(content).filter(|l| !is_tagged(l, marker)) {
        out.extend_from_slice(line);
        out.push(b'\n');
    }
    out
}

fn lines(content: &[u8]) -> impl Iterator<Item = &[u8]> {
    content
        .strip_suffix(b"\n")
        .unwrap_or(content)
        .split(|&b| b == b'\n')
        .filter(|_| !content.is_empty())
}

/// Whether `line` is tagged with exactly `marker`: the marker ends the line
/// (trailing spaces and `\r` aside) and stands alone, after a space or at its
/// start. A substring is not enough: profile ids `work` and `work-2` give
/// markers where one is the start of the other.
fn is_tagged(line: &[u8], marker: &str) -> bool {
    let end = line
        .iter()
        .rposition(|&b| !matches!(b, b' ' | b'\t' | b'\r'))
        .map_or(0, |i| i + 1);
    let Some(head) = line[..end].strip_suffix(marker.as_bytes()) else {
        return false;
    };
    head.is_empty() || head.ends_with(b" ")
}

/// Writes `data` beside `path` with `mode`, flushed to disk, then renames it over
/// `path`: readers see the old file or the new one, never a part.
fn replace_atomic(path: &Path, data: &[u8], mode: u32) -> Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".anclav-tmp.{}", std::process::id()));
    let tmp = PathBuf::from(tmp);
    let _ = fs::remove_file(&tmp);
    let written = (|| -> std::io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode)
            .open(&tmp)?;
        file.set_permissions(fs::Permissions::from_mode(mode))?;
        file.write_all(data)?;
        file.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written.with_context(|| format!("write {}", path.display()))
}

#[cfg(test)]
#[path = "direct_tagged_tests.rs"]
mod tests;
