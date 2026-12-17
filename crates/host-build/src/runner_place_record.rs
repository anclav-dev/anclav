//! The record of each bridge's own folder ([`crate::runner_place`]), so that the
//! folders a crashed VMM left in `/private/tmp` are removed: and only those.
//!
//! Each place writes `<anclav home>/host-build-places/<name>.lock` holding the
//! folder's path and keeps it locked (`flock`) while it lives; the kernel lets go
//! of the lock when the process ends, crashed or not. A sweep removes a recorded
//! folder only when nobody holds its record's lock, the record names a folder
//! called by 32 hex characters, and that folder is a real one (not a link) owned
//! by this user: never a folder found by its name alone.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use rustix::fs::{FlockOperation, flock};
use rustix::process::{Pid, Signal, getuid, kill_process};

use crate::error::HostBuildError;
use crate::snapshot_copy::remove_tree_force;

/// The records' folder inside the app's data folder.
pub const PLACE_RECORDS: &str = "host-build-places";
/// Hex characters in a place's name.
const NAME_LEN: usize = 32;

/// A held record of one living place.
#[derive(Debug)]
pub(crate) struct Record {
    path: PathBuf,
    _held: File,
}

impl Record {
    /// Records the place `root` in `records` and holds the record.
    pub(crate) fn hold(records: &Path, root: &Path) -> Result<Self, HostBuildError> {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(records)
            .map_err(|e| HostBuildError::io("create the host build places' records", e))?;
        let name = root.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        // Made whole (written and locked) before it has the name a sweep reads.
        let unfinished = records.join(format!("{name}.new"));
        let path = records.join(format!("{name}.lock"));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&unfinished)
            .map_err(|e| HostBuildError::io("record the bridge's folder", e))?;
        let made = flock(&file, FlockOperation::NonBlockingLockExclusive)
            .map_err(|e| HostBuildError::io("hold the bridge's record", e.into()))
            .and_then(|()| {
                file.write_all(root.as_os_str().as_encoded_bytes())
                    .and_then(|()| file.sync_all())
                    .and_then(|()| fs::rename(&unfinished, &path))
                    .map_err(|e| HostBuildError::io("record the bridge's folder", e))
            });
        if let Err(e) = made {
            let _ = fs::remove_file(&unfinished);
            return Err(e);
        }
        Ok(Self { path, _held: file })
    }
}

impl Drop for Record {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Removes the places recorded in `records` that no living process holds (left
/// by a crashed VMM), and their records: only folders directly in `base` (the
/// scratch base, `/private/tmp`). Answers how many folders went.
pub fn sweep_stale_places(records: &Path, base: &Path) -> usize {
    let base = fs::canonicalize(base).unwrap_or_else(|_| base.to_path_buf());
    let Ok(entries) = fs::read_dir(records) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "lock") {
            continue;
        }
        let Ok(mut file) = OpenOptions::new().read(true).write(true).open(&path) else {
            continue;
        };
        // Held: its place is alive.
        if flock(&file, FlockOperation::NonBlockingLockExclusive).is_err() {
            continue;
        }
        let mut text = String::new();
        if file.read_to_string(&mut text).is_ok()
            && let Some(folder) = ours(Path::new(text.trim()), &base)
        {
            // What the crashed VMM's runs left running (offline, in the sandbox)
            // ends before its folder (a project copy, maybe of an encrypted profile)
            // goes: by the runs' process groups, and by working folder.
            for pid in run_groups(&folder).into_iter().chain(working_in(&folder)) {
                if let Some(pid) = Pid::from_raw(pid) {
                    let _ = kill_process(pid, Signal::KILL);
                }
            }
            remove_tree_force(&folder);
            removed += 1;
        }
        let _ = fs::remove_file(&path);
    }
    removed
}

/// The file of a place where each run's process group is noted.
pub(crate) const RUNS: &str = "runs";

/// The processes in the run groups noted in `folder` ([`RUNS`]) that started
/// after the place was made (a group number reused since is left alone).
fn run_groups(folder: &Path) -> Vec<i32> {
    let groups: Vec<i32> = fs::read_to_string(folder.join(RUNS))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.trim().parse().ok())
        .collect();
    if groups.is_empty() {
        return Vec::new();
    }
    let age = fs::metadata(folder)
        .and_then(|m| m.created())
        .ok()
        .and_then(|made| made.elapsed().ok())
        .unwrap_or_default();
    let table = crate::runner_drain::bounded_output(
        std::process::Command::new(crate::runner_drain::PS).args(["-A", "-o", "pid=,pgid=,etime="]),
        crate::runner_drain::TOOL_DEADLINE,
    );
    in_groups(&table, &groups, age)
}

/// The processes of `ps -o pid=,pgid=,etime=` output `text` in one of `groups`
/// that started within `age`.
pub(crate) fn in_groups(text: &str, groups: &[i32], age: std::time::Duration) -> Vec<i32> {
    let inside: String = text
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let (pid, group, etime) = (words.next()?, words.next()?.parse::<i32>().ok()?, words.next()?);
            groups.contains(&group).then(|| format!("{pid} {etime}\n"))
        })
        .collect();
    crate::runner_drain::started_within(&inside, age)
}

/// This user's processes whose working folder is inside `folder` (`lsof`, bounded).
fn working_in(folder: &Path) -> Vec<i32> {
    let uid = getuid().as_raw().to_string();
    let text = crate::runner_drain::lsof(&["-a", "-u", &uid, "-d", "cwd"]);
    in_folder(&text, folder)
}

/// The processes of `lsof -F pdn` output `text` whose listed file is in `folder`.
pub(crate) fn in_folder(text: &str, folder: &Path) -> Vec<i32> {
    let mut pid = None;
    let mut out = Vec::new();
    for line in text.lines() {
        if let Some(p) = line.strip_prefix('p') {
            pid = p.parse::<i32>().ok();
        } else if let (Some(name), Some(p)) = (line.strip_prefix('n'), pid)
            && Path::new(name).starts_with(folder)
            && !out.contains(&p)
        {
            out.push(p);
        }
    }
    out
}

/// `folder` when it is one a place makes: directly in `base`, named by 32 hex
/// characters, a real folder (not a link) owned by this user.
fn ours(folder: &Path, base: &Path) -> Option<PathBuf> {
    if folder.parent() != Some(base) {
        return None;
    }
    let name = folder.file_name()?.to_str()?;
    let hex = name.len() == NAME_LEN && name.bytes().all(|b| b.is_ascii_hexdigit());
    let meta = fs::symlink_metadata(folder).ok()?;
    (hex && folder.is_absolute() && meta.is_dir() && meta.uid() == getuid().as_raw())
        .then(|| folder.to_path_buf())
}

#[cfg(test)]
#[path = "runner_place_record_tests.rs"]
mod tests;
