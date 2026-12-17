//! A Linux machine's numbers per process beyond `/proc/<pid>/stat`, for the
//! «Processes» views: how often its threads wake up, the files it holds
//! open, the bytes it moved to and from storage, its TCP traffic. Each is
//! read only while its view is shown ([`ProcessDetail`]); the guest agent and
//! the Direct VPS helper read them the same way. A process the reader may not
//! look into (another user's, on a server) gets no number, never a zero.

mod diag;
mod net;
mod procfiles;
#[cfg(any(target_os = "linux", test))]
mod tcp_counts;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anclav_domain::{ProcessDetail, ProcessNumbers, ProcessReads};

pub use diag::{SocketSource, TcpSocket};

use crate::net::NetTracker;

/// A process the reader is asked about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcRef {
    pub pid: u32,
    /// When it started, in the kernel's ticks since boot.
    pub started: u64,
}

/// Reads the further numbers of a procfs at `root`, keeping what a rate or
/// a running total needs between two readings.
pub struct DetailReader {
    root: PathBuf,
    /// Each thread's voluntary switches at the last reading, and when it was;
    /// `None` while the CPU view was not shown (its first reading only starts
    /// counting).
    switches: Option<(Instant, HashMap<u32, u64>)>,
    net: NetTracker,
    sockets: Option<Box<dyn SocketSource>>,
    /// Whether each process's descriptors may be looked into, found once.
    readable: HashMap<(u32, u64), bool>,
    /// The connections could not be read and that was said once: not again
    /// each second while the network view is shown.
    told: bool,
}

impl std::fmt::Debug for DetailReader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DetailReader")
            .field("root", &self.root)
            .finish_non_exhaustive()
    }
}

const MILLIS_PER_SECOND: u128 = 1000;

impl DetailReader {
    /// A reader of the procfs at `root` whose TCP connections come from
    /// `sockets` (none: the network view has nothing to read).
    pub fn new(root: impl Into<PathBuf>, sockets: Option<Box<dyn SocketSource>>) -> Self {
        Self {
            root: root.into(),
            switches: None,
            net: NetTracker::default(),
            sockets,
            readable: HashMap::new(),
            told: false,
        }
    }

    /// The kernel's own procfs and connections (on Linux; their socket is
    /// open only while the network view is read).
    pub fn system() -> Self {
        #[cfg(target_os = "linux")]
        let sockets = Some(Box::new(diag::Kernel::default()) as Box<dyn SocketSource>);
        #[cfg(not(target_os = "linux"))]
        let sockets = None;
        Self::new("/proc", sockets)
    }

    /// The numbers `details` need for each of `procs` (in their order), and
    /// which were read. A view not asked for is not read, and what it keeps
    /// between readings is dropped.
    pub fn read(
        &mut self,
        details: &[ProcessDetail],
        procs: &[ProcRef],
    ) -> (Vec<ProcessNumbers>, ProcessReads) {
        let mut numbers = vec![ProcessNumbers::default(); procs.len()];
        let mut reads = ProcessReads::default();
        let dirs: Vec<PathBuf> = procs.iter().map(|p| self.root.join(p.pid.to_string())).collect();
        if details.contains(&ProcessDetail::Cpu) {
            if self.wakeups(&dirs, &mut numbers) {
                reads.details.push(ProcessDetail::Cpu);
            }
        } else {
            self.switches = None;
        }
        if details.contains(&ProcessDetail::Memory) {
            for (n, dir) in numbers.iter_mut().zip(&dirs) {
                n.open_files = procfiles::open_files(dir);
            }
            reads.details.push(ProcessDetail::Memory);
        }
        if details.contains(&ProcessDetail::Disk) {
            for (n, dir) in numbers.iter_mut().zip(&dirs) {
                let disk = procfiles::disk(dir);
                n.disk_read = disk.map(|d| d.0);
                n.disk_written = disk.map(|d| d.1);
            }
            reads.details.push(ProcessDetail::Disk);
        }
        if details.contains(&ProcessDetail::Network) {
            match self.network(procs, &dirs, &mut numbers) {
                Ok(()) => reads.details.push(ProcessDetail::Network),
                Err(e) => reads.network_unsupported = e.kind() == std::io::ErrorKind::Unsupported,
            }
        } else {
            self.net = NetTracker::default();
            self.readable.clear();
            self.told = false;
            if let Some(source) = self.sockets.as_mut() {
                source.rest();
            }
        }
        (numbers, reads)
    }

    /// Wakeups a second since the last reading: a thread born since counts
    /// whole, one that ended is not counted. The first reading only starts.
    fn wakeups(&mut self, dirs: &[PathBuf], numbers: &mut [ProcessNumbers]) -> bool {
        let now = Instant::now();
        let mut all = HashMap::new();
        let mut per_process: Vec<Option<Vec<u32>>> = Vec::with_capacity(dirs.len());
        for dir in dirs {
            let mut threads = HashMap::new();
            per_process.push(
                procfiles::thread_switches(dir, &mut threads).then(|| threads.keys().copied().collect()),
            );
            all.extend(threads);
        }
        let before = self.switches.replace((now, all));
        let Some((then, earlier)) = before else {
            return false;
        };
        let Some((_, all)) = &self.switches else {
            return false;
        };
        let millis = now.duration_since(then).as_millis().max(1);
        for (n, tids) in numbers.iter_mut().zip(per_process) {
            n.wakeups = tids.map(|tids| {
                let since: u64 = tids
                    .iter()
                    .map(|t| {
                        let now = all.get(t).copied().unwrap_or(0);
                        now.saturating_sub(earlier.get(t).copied().unwrap_or(0))
                    })
                    .sum();
                u32::try_from(u128::from(since) * MILLIS_PER_SECOND / millis).unwrap_or(u32::MAX)
            });
        }
        true
    }

    fn network(
        &mut self,
        procs: &[ProcRef],
        dirs: &[PathBuf],
        numbers: &mut [ProcessNumbers],
    ) -> std::io::Result<()> {
        let Some(source) = self.sockets.as_mut() else {
            return Err(std::io::ErrorKind::NotFound.into());
        };
        let sockets = source.tcp().inspect_err(|e| {
            if !self.told {
                eprintln!("proc-detail: connections not read: {e}");
                self.told = true;
            }
        })?;
        let root = self.root.clone();
        let totals = self.net.update(&sockets, procs, |pid| {
            procfiles::sockets(&root.join(pid.to_string()))
        });
        let mut readable = HashMap::with_capacity(procs.len());
        for ((n, p), dir) in numbers.iter_mut().zip(procs).zip(dirs) {
            let key = (p.pid, p.started);
            let can = self
                .readable
                .get(&key)
                .copied()
                .unwrap_or_else(|| fd_readable(dir));
            readable.insert(key, can);
            // Only a process whose descriptors can be looked into has a number.
            n.net = can.then(|| totals.get(&key).copied().unwrap_or_default());
        }
        self.readable = readable;
        Ok(())
    }
}

/// Whether the process's descriptors may be looked into.
fn fd_readable(dir: &Path) -> bool {
    std::fs::read_dir(dir.join("fd")).is_ok()
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
