//! The machine's processes as the kernel tells them in `/proc`: a few small
//! files a process (a process's `stat` parsed by `procfs-core`), turned into
//! a sample from two readings a second apart.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use anclav_domain::{
    MachineProcess, ONE_CORE, PROCESS_ARGS_MAX, PROCESS_NAME_MAX, PROCESSES_MAX, ProcessKind, ProcessNumbers,
    ProcessReads, ProcessSample, process_text,
};
use procfs_core::FromRead;

/// `PF_KTHREAD` in a process's flags: one of the kernel's own threads.
pub const KERNEL_THREAD: u64 = 0x0020_0000;
/// The first uid of a person's account (Debian's `FIRST_UID`); 65534 is nobody.
const FIRST_UID: u32 = 1000;
const NOBODY: u32 = 65534;
/// The kernel cuts a process's name (`comm`) to this many bytes.
const COMM_MAX: usize = 15;
const KIB: u64 = 1024;
/// `/proc/uptime` in hundredths of a second.
const CENTIS: u64 = 100;
const MILLIS: u64 = 1000;

/// One process's line of `/proc/<pid>/stat`, the fields wanted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stat {
    pub comm: String,
    /// The process that started it (its parent's pid).
    pub parent: u32,
    pub flags: u64,
    /// User and system time, in clock ticks.
    pub ticks: u64,
    pub threads: u32,
    /// Since boot, in clock ticks.
    pub started: u64,
    pub rss_pages: u64,
}

/// One `/proc/<pid>/stat` line, parsed by `procfs-core` (the name may hold
/// spaces and parentheses).
pub fn parse_stat(line: &str) -> Option<Stat> {
    let s = procfs_core::process::Stat::from_read(line.as_bytes()).ok()?;
    Some(Stat {
        comm: s.comm,
        parent: u32::try_from(s.ppid).ok()?,
        flags: u64::from(s.flags),
        ticks: s.utime.checked_add(s.stime)?,
        threads: u32::try_from(s.num_threads).ok()?,
        started: s.starttime,
        rss_pages: s.rss,
    })
}

/// The processes `parent` started, from the procfs at `root`; one that ends
/// meanwhile is not there.
pub fn children_of(root: &Path, parent: u32) -> Vec<u32> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let pid = entry.file_name().to_str()?.parse::<u32>().ok()?;
            let line = std::fs::read_to_string(entry.path().join("stat")).ok()?;
            (parse_stat(&line)?.parent == parent).then_some(pid)
        })
        .collect()
}

/// The whole machine's CPU from `/proc/stat`: all ticks, the idle ones, and
/// how many cores.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cpu {
    pub total: u64,
    pub idle: u64,
    pub cores: u16,
}

pub fn parse_cpu(text: &str) -> Option<Cpu> {
    let mut lines = text.lines();
    let first: Vec<u64> = lines
        .next()?
        .strip_prefix("cpu ")?
        .split_whitespace()
        .filter_map(|v| v.parse().ok())
        .collect();
    // user nice system idle iowait irq softirq steal (guest time is in user).
    let total = first.iter().take(8).sum();
    let idle = first.get(3)? + first.get(4).copied().unwrap_or(0);
    let cores = lines
        .take_while(|l| l.starts_with("cpu"))
        .filter(|l| l.as_bytes().get(3).is_some_and(u8::is_ascii_digit))
        .count();
    Some(Cpu {
        total,
        idle,
        cores: u16::try_from(cores).ok()?.max(1),
    })
}

/// `MemTotal` and `MemAvailable` of `/proc/meminfo`, in bytes.
pub fn parse_meminfo(text: &str) -> Option<(u64, u64)> {
    let kib = |key: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(key))
            .and_then(|v| v.trim().trim_end_matches("kB").trim().parse::<u64>().ok())
            .map(|v| v * KIB)
    };
    Some((kib("MemTotal:")?, kib("MemAvailable:")?))
}

/// `/proc/uptime`'s first number, in hundredths of a second.
pub fn parse_uptime(text: &str) -> Option<u64> {
    let (secs, frac) = text.split_whitespace().next()?.split_once('.')?;
    let centis: u64 = frac.get(..2)?.parse().ok()?;
    secs.parse::<u64>().ok()?.checked_mul(CENTIS)?.checked_add(centis)
}

/// Uid → name, from `/etc/passwd`.
pub fn parse_passwd(text: &str) -> HashMap<u32, String> {
    text.lines()
        .filter_map(|l| {
            let mut f = l.split(':');
            let name = f.next()?;
            let uid = f.nth(1)?.parse().ok()?;
            Some((uid, name.to_owned()))
        })
        .collect()
}

/// A process's name and arguments from its `comm` and `cmdline`: the
/// program's file name when the kernel cut `comm` short of it.
pub fn naming(comm: &str, cmdline: &[u8]) -> (String, String) {
    let mut parts = cmdline.split(|b| *b == 0).filter(|p| !p.is_empty());
    let program = parts.next().map(String::from_utf8_lossy);
    let args: Vec<String> = parts.map(|p| String::from_utf8_lossy(p).into_owned()).collect();
    let file = program
        .as_deref()
        .and_then(|p| p.rsplit('/').next())
        .unwrap_or("");
    let name = if comm.len() >= COMM_MAX && file.starts_with(comm) {
        file
    } else {
        comm
    };
    (
        process_text(name, PROCESS_NAME_MAX),
        process_text(&args.join(" "), PROCESS_ARGS_MAX),
    )
}

/// What stays of a process from one reading to the next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    pub name: String,
    pub args: String,
    pub uid: u32,
    /// Runs the agent's own program.
    pub agent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proc {
    pub pid: u32,
    pub stat: Stat,
    pub known: Known,
}

/// The machine at one moment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reading {
    pub uptime: u64,
    pub cpu: Cpu,
    pub memory_total: u64,
    pub memory_available: u64,
    pub procs: Vec<Proc>,
}

/// Reads `/proc` (or a tree like it); what a process is named and who runs
/// it is read once per process, its numbers every time.
#[derive(Debug)]
pub struct ProcReader {
    root: PathBuf,
    own_program: Option<PathBuf>,
    known: HashMap<(u32, u64), (String, Known)>,
}

impl ProcReader {
    pub fn new(root: impl Into<PathBuf>, own_program: Option<PathBuf>) -> Self {
        Self {
            root: root.into(),
            own_program,
            known: HashMap::new(),
        }
    }

    pub fn read(&mut self) -> io::Result<Reading> {
        let text = |name: &str| std::fs::read_to_string(self.root.join(name));
        let bad = |what: &str| io::Error::new(io::ErrorKind::InvalidData, format!("unreadable {what}"));
        let (memory_total, memory_available) =
            parse_meminfo(&text("meminfo")?).ok_or_else(|| bad("meminfo"))?;
        let mut reading = Reading {
            uptime: parse_uptime(&text("uptime")?).ok_or_else(|| bad("uptime"))?,
            cpu: parse_cpu(&text("stat")?).ok_or_else(|| bad("stat"))?,
            memory_total,
            memory_available,
            procs: Vec::new(),
        };
        let mut seen = HashMap::with_capacity(self.known.len());
        for entry in std::fs::read_dir(&self.root)?.flatten() {
            let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else {
                continue;
            };
            // A process that ended meanwhile is simply not in this reading.
            let Some(proc) = self.process(pid, &entry.path()) else {
                continue;
            };
            seen.insert(
                (pid, proc.stat.started),
                (proc.stat.comm.clone(), proc.known.clone()),
            );
            reading.procs.push(proc);
        }
        self.known = seen;
        Ok(reading)
    }

    fn process(&self, pid: u32, dir: &Path) -> Option<Proc> {
        let stat = parse_stat(&std::fs::read_to_string(dir.join("stat")).ok()?)?;
        if stat.flags & KERNEL_THREAD != 0 {
            return None;
        }
        // A process that ran another program since is named anew.
        let known = match self.known.get(&(pid, stat.started)) {
            Some((comm, known)) if *comm == stat.comm => known.clone(),
            _ => self.identify(dir, &stat.comm)?,
        };
        Some(Proc { pid, stat, known })
    }

    fn identify(&self, dir: &Path, comm: &str) -> Option<Known> {
        use std::os::unix::fs::MetadataExt;
        let uid = std::fs::metadata(dir).ok()?.uid();
        let cmdline = std::fs::read(dir.join("cmdline")).unwrap_or_default();
        let (name, args) = naming(comm, &cmdline);
        let program = std::fs::read_link(dir.join("exe")).ok();
        let agent = self.own_program.is_some() && program == self.own_program;
        Some(Known {
            name,
            args,
            uid,
            agent,
        })
    }
}

/// What turns ticks and pages into the sample's units.
#[derive(Debug, Clone, Default)]
pub struct Units {
    pub page_bytes: u64,
    pub ticks_per_second: u64,
    pub users: HashMap<u32, String>,
    /// The agent's own pid.
    pub own_pid: u32,
}

/// The machine between two readings.
pub fn sample(before: &Reading, now: &Reading, units: &Units) -> ProcessSample {
    let wall_ticks = now.uptime.saturating_sub(before.uptime) * units.ticks_per_second / CENTIS;
    let cores = now.cpu.cores;
    let total = now.cpu.total.saturating_sub(before.cpu.total);
    let idle = now.cpu.idle.saturating_sub(before.cpu.idle);
    let busy = total.saturating_sub(idle);
    let machine = share(
        busy.saturating_mul(u64::from(cores)),
        total,
        u64::from(cores) * u64::from(ONE_CORE),
    );
    let earlier: HashMap<(u32, u64), u64> = before
        .procs
        .iter()
        .map(|p| ((p.pid, p.stat.started), p.stat.ticks))
        .collect();
    let seconds = now.uptime / CENTIS;
    let mut processes: Vec<MachineProcess> = now
        .procs
        .iter()
        .map(|p| {
            let ran = earlier
                .get(&(p.pid, p.stat.started))
                .map_or(0, |t| p.stat.ticks.saturating_sub(*t));
            MachineProcess {
                pid: p.pid,
                started: p.stat.started,
                name: p.known.name.clone(),
                args: p.known.args.clone(),
                user: units
                    .users
                    .get(&p.known.uid)
                    .cloned()
                    .unwrap_or_else(|| p.known.uid.to_string()),
                cpu: share(ran, wall_ticks, u64::from(ONE_CORE) * 64),
                memory: p.stat.rss_pages * units.page_bytes,
                up: seconds.saturating_sub(p.stat.started / units.ticks_per_second.max(1)),
                kind: kind(p, units.own_pid),
                more: ProcessNumbers {
                    cpu_time: Some(p.stat.ticks.saturating_mul(MILLIS) / units.ticks_per_second.max(1)),
                    threads: Some(p.stat.threads),
                    ..ProcessNumbers::default()
                },
            }
        })
        .collect();
    if processes.len() > PROCESSES_MAX {
        processes.sort_by(|a, b| (b.cpu, b.memory).cmp(&(a.cpu, a.memory)));
        processes.truncate(PROCESSES_MAX);
    }
    processes.sort_by_key(|p| p.pid);
    ProcessSample {
        cpu: machine,
        cores,
        memory_used: now.memory_total.saturating_sub(now.memory_available),
        memory_total: now.memory_total,
        processes,
        reads: ProcessReads {
            times: true,
            ..ProcessReads::default()
        },
    }
}

/// `part` of `whole` in thousandths of one core, at most `cap`.
fn share(part: u64, whole: u64, cap: u64) -> u32 {
    if whole == 0 {
        return 0;
    }
    let milli = part.saturating_mul(u64::from(ONE_CORE)) / whole;
    u32::try_from(milli.min(cap)).unwrap_or(u32::MAX)
}

fn kind(p: &Proc, own_pid: u32) -> ProcessKind {
    if p.pid == 1 || p.pid == own_pid || p.known.agent {
        ProcessKind::Protected
    } else if p.known.uid >= FIRST_UID && p.known.uid != NOBODY {
        ProcessKind::User
    } else {
        ProcessKind::System
    }
}

#[cfg(test)]
#[path = "procfs_tests.rs"]
mod tests;
