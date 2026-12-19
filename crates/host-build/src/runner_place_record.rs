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
use std::time::Duration;

use rustix::fs::{FlockOperation, flock};
use rustix::process::{Pid, Signal, getpid, getuid, kill_process};

use crate::error::HostBuildError;
use crate::runner_tree::StartTime;
use crate::snapshot_copy::remove_tree_force;

/// The records' folder inside the app's data folder.
pub const PLACE_RECORDS: &str = "host-build-places";
/// Hex characters in a place's name.
const NAME_LEN: usize = 32;
/// Age after which an unfinished `.new` record is considered abandoned by a
/// crash mid-`Record::hold` and swept if its lock is free.
const STALE_NEW_AGE: Duration = Duration::from_secs(60);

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
    let me = getpid().as_raw_nonzero().get();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        // Never follow symlinks or touch non-regular files inside `records`.
        if !meta.file_type().is_file() {
            continue;
        }
        match ext {
            "lock" => {}
            "new" => {
                let stale = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .is_some_and(|age| age > STALE_NEW_AGE);
                if !stale {
                    continue;
                }
            }
            _ => continue,
        }
        let Ok(mut file) = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&path)
        else {
            continue;
        };
        // Held: its place is alive.
        if flock(&file, FlockOperation::NonBlockingLockExclusive).is_err() {
            continue;
        }
        let mut text = String::new();
        if file.read_to_string(&mut text).is_ok()
            && !text.trim().is_empty()
            && let Some(folder) = ours(Path::new(text.trim()), &base)
        {
            // What the crashed VMM's runs left running (offline, in the sandbox)
            // ends before its folder (a project copy, maybe of an encrypted profile)
            // goes: by the runs' process groups, and by working folder.
            for pid in run_groups(&folder).into_iter().chain(working_in(&folder)) {
                if pid > 1
                    && pid != me
                    && let Some(pid) = Pid::from_raw(pid)
                {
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

/// Directory inside a place where active runs keep `<pid>.pgid` while live.
pub(crate) const RUNS: &str = "runs";

/// One active run group noted in `<place>/runs/<pid>.pgid`: its group id (the
/// leader's pid), the leader's exact start time, and the upper time bound
/// (`started + timeout.min(MAX_TIMEOUT) + 60s`) past which no child of that run
/// could have started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NotedGroup {
    pub(crate) pgid: i32,
    pub(crate) started: StartTime,
    pub(crate) max_end: StartTime,
}

/// Parses `<pgid>\t<started_unix>\t<max_end_unix>` lines. Legacy or malformed
/// lines without a verified start time and bounded upper window are ignored so
/// PGID reuse can never cause an unrelated process to be killed.
pub(crate) fn parse_noted_groups(text: &str) -> Vec<NotedGroup> {
    let max_span = i64::try_from(crate::port::MAX_TIMEOUT.as_secs().saturating_add(60)).unwrap_or(1860);
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split('\t');
            let pgid = parts.next()?.trim().parse::<i32>().ok()?;
            let started_secs = parts.next()?.trim().parse::<i64>().ok()?;
            let max_end_secs = parts.next()?.trim().parse::<i64>().ok()?;
            if parts.next().is_some()
                || pgid <= 1
                || max_end_secs < started_secs
                || max_end_secs.saturating_sub(started_secs) > max_span
            {
                return None;
            }
            Some(NotedGroup {
                pgid,
                started: StartTime::from_unix_secs(started_secs),
                max_end: StartTime::from_unix_secs(max_end_secs),
            })
        })
        .collect()
}

/// The processes in active run groups recorded under `folder/runs/*.pgid` whose
/// group leader (if still alive) matches the noted start time and whose own
/// start time lies within `[group.started, group.max_end]`.
fn run_groups(folder: &Path) -> Vec<i32> {
    let Ok(entries) = fs::read_dir(folder.join(RUNS)) else {
        return Vec::new();
    };
    let mut groups = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "pgid") {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.file_type().is_file() {
            continue;
        }
        let Ok(mut file) = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&path)
        else {
            continue;
        };
        let mut text = String::new();
        if file.read_to_string(&mut text).is_ok() {
            groups.extend(parse_noted_groups(&text));
        }
    }
    if groups.is_empty() {
        return Vec::new();
    }
    let table = crate::runner_drain::bounded_output(
        std::process::Command::new(crate::runner_drain::PS).args(["-A", "-o", "pid=,pgid=,lstart="]),
        crate::runner_drain::TOOL_DEADLINE,
    );
    in_groups(&table, &groups)
}

/// Processes from `ps -A -o pid=,pgid=,lstart=` (`LC_ALL=C`, `TZ=UTC`) in
/// `groups` that are safe to kill:
/// - if a process with `pid == group.pgid` exists, its start time MUST equal
///   `group.started` (otherwise the PGID was reused — kill nothing in it);
/// - every returned member has `group.started <= member.started <= group.max_end`.
pub(crate) fn in_groups(text: &str, groups: &[NotedGroup]) -> Vec<i32> {
    struct Entry {
        pid: i32,
        pgid: i32,
        started: StartTime,
    }
    let entries: Vec<Entry> = text
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let pid = words.next()?.parse::<i32>().ok()?;
            let group_id = words.next()?.parse::<i32>().ok()?;
            if pid <= 1 || group_id <= 1 {
                return None;
            }
            let rest = words.collect::<Vec<_>>().join(" ");
            let started = StartTime::parse(&rest)?;
            Some(Entry {
                pid,
                pgid: group_id,
                started,
            })
        })
        .collect();

    let mut out = Vec::new();
    for group in groups {
        if let Some(leader) = entries.iter().find(|e| e.pid == group.pgid)
            && leader.started != group.started
        {
            continue;
        }
        for entry in &entries {
            if entry.pgid == group.pgid
                && entry.started >= group.started
                && entry.started <= group.max_end
                && !out.contains(&entry.pid)
            {
                out.push(entry.pid);
            }
        }
    }
    out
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
