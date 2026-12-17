//! The machines' connection logs in their run directories (`net.log` and
//! `net-refused.log`, one JSON line per event, written by the VMM's network).
//!
//! Reading is bounded and follows the files: the first read of a machine's logs
//! takes the last part of each file, later ones only what was appended since
//! (`log_file.rs`, `tail.rs`), so a full log (several megabytes) costs the same as a short one
//! and a growing one costs what it grew by. The VMM appends, so a file emptied
//! here keeps being written from its start.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use anclav_app::{Blocked, Connection, ConnectionLog};
use anclav_domain::ProfileId;
use anclav_vmm_protocol::{NET_LOG, NET_REFUSED_LOG, ROTATED_SUFFIX, records_dir};

use crate::log_file::LogFile;

type Result<T> = std::result::Result<T, anclav_app::AdapterError>;

pub struct RunLogs {
    root: PathBuf,
    run_dir: Box<dyn Fn(&ProfileId) -> PathBuf + Send + Sync>,
    /// What was read of each machine's logs so far.
    read: Mutex<HashMap<ProfileId, MachineLogs>>,
}

impl std::fmt::Debug for RunLogs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RunLogs")
            .field("root", &self.root)
            .finish_non_exhaustive()
    }
}

impl RunLogs {
    /// `root` holds every machine's run directory; `run_dir` names one machine's.
    pub fn new(root: PathBuf, run_dir: impl Fn(&ProfileId) -> PathBuf + Send + Sync + 'static) -> Self {
        Self {
            root,
            run_dir: Box::new(run_dir),
            read: Mutex::new(HashMap::new()),
        }
    }

    /// One machine's run directory.
    pub(crate) fn dir_of(&self, id: &ProfileId) -> PathBuf {
        (self.run_dir)(id)
    }

    fn read(&self) -> MutexGuard<'_, HashMap<ProfileId, MachineLogs>> {
        self.read.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Every log file of every machine, the rotated ones included.
    fn files(&self) -> io::Result<Vec<PathBuf>> {
        let mut out = Vec::new();
        let dirs = match fs::read_dir(&self.root) {
            Ok(d) => d,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(out),
            Err(e) => return Err(e),
        };
        for dir in dirs {
            let dir = records_dir(&dir?.path());
            for name in [NET_LOG, NET_REFUSED_LOG] {
                for file in [dir.join(name), dir.join(format!("{name}{ROTATED_SUFFIX}"))] {
                    if file.is_file() {
                        out.push(file);
                    }
                }
            }
        }
        Ok(out)
    }
}

/// The current file is emptied (its VMM may still append to it); a rotated one
/// is removed.
fn empty(file: &Path) -> io::Result<()> {
    if file.to_string_lossy().ends_with(ROTATED_SUFFIX) {
        fs::remove_file(file)
    } else {
        File::options().write(true).open(file)?.set_len(0)
    }
}

/// A machine's two logs as read so far.
#[derive(Debug)]
struct MachineLogs {
    connections: LogFile,
    refusals: LogFile,
}

impl RunLogs {
    /// A machine's logs, with what was appended to them since the last read.
    fn followed<T>(&self, id: &ProfileId, then: impl FnOnce(&MachineLogs) -> T) -> Result<T> {
        let dir = records_dir(&(self.run_dir)(id));
        let mut read = self.read();
        let logs = read.entry(id.clone()).or_insert_with(|| MachineLogs {
            connections: LogFile::new(),
            refusals: LogFile::new(),
        });
        logs.connections.follow(&dir.join(NET_LOG))?;
        logs.refusals.follow(&dir.join(NET_REFUSED_LOG))?;
        Ok(then(logs))
    }
}

/// The newest `limit` of `rows`, newest first.
fn newest<'a>(rows: impl Iterator<Item = &'a Connection>, limit: usize) -> Vec<Connection> {
    let mut all: Vec<Connection> = rows.cloned().collect();
    all.sort_by(|a, b| b.at.total_cmp(&a.at));
    all.truncate(limit);
    all
}

impl ConnectionLog for RunLogs {
    fn recent(&self, id: &ProfileId, limit: usize) -> Result<Vec<Connection>> {
        self.followed(id, |logs| {
            newest(logs.connections.rows.iter().chain(&logs.refusals.rows), limit)
        })
    }

    fn refused(&self, id: &ProfileId, limit: usize) -> Result<Vec<Connection>> {
        self.followed(id, |logs| newest(logs.refusals.rows.iter(), limit))
    }

    fn blocked_since(&self, id: &ProfileId, since: f64) -> Result<Blocked> {
        self.followed(id, |logs| logs.refusals.blocked.since(since))
    }

    fn size_bytes(&self) -> Result<u64> {
        let mut total = 0;
        for f in self.files()? {
            total += fs::metadata(f)?.len();
        }
        Ok(total)
    }

    fn prune(&self, age: Duration) -> Result<usize> {
        let now = SystemTime::now();
        let mut pruned = 0;
        for f in self.files()? {
            let written = fs::metadata(&f)?.modified()?;
            let old = now.duration_since(written).is_ok_and(|d| d > age);
            if old && fs::metadata(&f)?.len() > 0 {
                empty(&f)?;
                pruned += 1;
            }
        }
        if pruned > 0 {
            // An emptied file may grow past where it was read before the next read.
            self.read().clear();
        }
        Ok(pruned)
    }

    fn clear(&self) -> Result<()> {
        for f in self.files()? {
            empty(&f)?;
        }
        self.read().clear();
        Ok(())
    }
}

#[cfg(test)]
#[path = "logs_tests.rs"]
mod tests;
