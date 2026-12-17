//! What a process holds of a machine on a server, kept where every process of
//! this computer sees it (the app, the command line in a few terminals, the
//! MCP server share one connection to each server): under the state root's
//! `held/`, files locked with `flock` ([`Held`]) that a holder lets go of when
//! it is dropped, and the kernel with their process, however it ends. The files
//! stay, so a lock is never taken on a file another process is about to replace.
//!
//! - `<machine>.<run>.vault-proxy.lock`: held by the one process that serves
//!   a running Direct VPS profile's API keys (its vault proxy) for that run of
//!   it (`<machine>.vault-run.json`, drawn at each start). Only it hands the
//!   server a proxy token and publishes its socket there; every other process
//!   reads the machine's status and leaves both alone.
//! - `<machine>.ports.json` (under `<machine>.ports.lock`): the host ports
//!   forwarded to a Direct VPS profile, whoever opened them; any process
//!   lists, closes and, at the machine's stop, cancels them.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

/// A lock this process holds until it is dropped (or the process ends).
pub(crate) use anclav_vmm_protocol::lock::FileLock as Held;

const PRIVATE_DIR: u32 = 0o700;
const PRIVATE_FILE: u32 = 0o600;

fn open(path: &Path) -> io::Result<File> {
    if let Some(dir) = path.parent() {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(PRIVATE_DIR)
            .create(dir)?;
    }
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(PRIVATE_FILE)
        .open(path)
}

/// Holds the lock at `path` when no one else does; `None`, at once, while
/// another holder (a thread or process) keeps it.
pub(crate) fn try_hold(path: &Path) -> io::Result<Option<Held>> {
    Held::try_exclusive(open(path)?)
}

/// Waits for, then holds, the lock at `path`.
pub(crate) fn hold(path: &Path) -> io::Result<Held> {
    Held::exclusive(open(path)?)
}

/// Reads `file` (empty when there is none), lets `change` change it and writes
/// it back (temporary file, rename) when `change` says it changed (`.1`), all
/// under `lock`, which every process takes for this file.
pub(crate) fn update<T, R>(
    lock: &Path,
    file: &Path,
    change: impl FnOnce(&mut T) -> (R, bool),
) -> io::Result<R>
where
    T: Default + Serialize + DeserializeOwned,
{
    let _held = hold(lock)?;
    let mut value = read(file)?;
    let (answer, changed) = change(&mut value);
    if changed {
        let tmp = file.with_extension(format!("{}.tmp", std::process::id()));
        let mut out = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(PRIVATE_FILE)
            .open(&tmp)?;
        out.write_all(&serde_json::to_vec(&value)?)?;
        out.sync_all()?;
        fs::rename(&tmp, file)?;
    }
    Ok(answer)
}

/// What `file` holds now (empty when there is none); a whole file, as writes
/// replace it whole.
pub(crate) fn read<T: Default + DeserializeOwned>(file: &Path) -> io::Result<T> {
    match fs::read(file) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(e),
    }
}

/// Where machine `short` (its run folder's name) keeps the files of `what`.
pub(crate) fn path(state_root: &Path, short: &str, what: &str) -> PathBuf {
    state_root.join("held").join(format!("{short}.{what}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_lock_is_not_taken_by_another_holder_until_it_goes() {
        let dir = tempfile::tempdir().unwrap();
        let path = path(dir.path(), "m-1", "vault-proxy.lock");
        let first = try_hold(&path).unwrap().expect("free at first");
        assert!(try_hold(&path).unwrap().is_none(), "two holders at once");
        drop(first);
        assert!(try_hold(&path).unwrap().is_some(), "let go with its holder");
        assert!(path.exists(), "the file stays");
    }
}
