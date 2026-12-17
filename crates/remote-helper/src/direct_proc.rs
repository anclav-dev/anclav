//! Zero-unsafe `/proc` process sampler and UID-scoped signal handler for
//! `DirectHost` VPS profiles (ADR 0032): powers the live Processes tab and
//! CPU/RAM charts without requiring root or KVM. The views' costlier numbers
//! come from `proc-detail`, as in a machine; another user's processes may
//! not be looked into, so theirs stay without them.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use anclav_domain::{
    MachineProcess, ONE_CORE, PROCESS_ARGS_MAX, PROCESS_NAME_MAX, PROCESSES_MAX, ProcessDetail, ProcessKind,
    ProcessNumbers, ProcessReads, ProcessSample, ProcessSignal, SignalRefusal, process_text,
};
use anclav_proc_detail::{DetailReader, ProcRef};
use procfs_core::FromRead;

const PROC_ROOT: &str = "/proc";
const MILLIS: u64 = 1000;

#[derive(Debug, Clone)]
struct ProcSnap {
    pid: u32,
    started: u64,
    cpu_ticks: u64,
    threads: u32,
    rss_pages: u64,
    uid: u32,
    name: String,
    args: String,
}

#[derive(Debug, Clone)]
struct Reading {
    total_cpu: u64,
    idle_cpu: u64,
    cores: u16,
    uptime_s: u64,
    mem_total: u64,
    mem_used: u64,
    procs: HashMap<(u32, u64), ProcSnap>,
}

/// Stateful 1-second `/proc` delta sampler for a single `WatchProcesses` stream.
pub(crate) struct DirectProcSampler {
    page_bytes: u64,
    ticks_per_sec: u64,
    own_uid: u32,
    own_pid: u32,
    users: HashMap<u32, String>,
    before: Option<Reading>,
    details: Vec<ProcessDetail>,
    detail: DetailReader,
}

impl DirectProcSampler {
    pub(crate) fn new(details: &[ProcessDetail]) -> Self {
        Self {
            page_bytes: rustix::param::page_size() as u64,
            ticks_per_sec: rustix::param::clock_ticks_per_second().max(1),
            own_uid: rustix::process::getuid().as_raw(),
            own_pid: std::process::id(),
            users: parse_passwd(&fs::read_to_string("/etc/passwd").unwrap_or_default()),
            before: None,
            details: ProcessDetail::union(details.iter().copied()),
            detail: DetailReader::system(),
        }
    }

    /// The views read from the next sample on.
    pub(crate) fn set_details(&mut self, details: &[ProcessDetail]) {
        self.details = ProcessDetail::union(details.iter().copied());
    }

    pub(crate) fn next_sample(&mut self) -> Option<ProcessSample> {
        let now = read_proc(Path::new(PROC_ROOT))?;
        let mut out = self.before.as_ref().map(|prev| self.diff(prev, &now));
        if let Some(sample) = out.as_mut() {
            let refs: Vec<ProcRef> = sample
                .processes
                .iter()
                .map(|p| ProcRef {
                    pid: p.pid,
                    started: p.started,
                })
                .collect();
            let (numbers, reads) = self.detail.read(&self.details, &refs);
            for (p, n) in sample.processes.iter_mut().zip(numbers) {
                p.more = ProcessNumbers {
                    cpu_time: p.more.cpu_time,
                    threads: p.more.threads,
                    ..n
                };
            }
            sample.reads = ProcessReads { times: true, ..reads };
        }
        self.before = Some(now);
        out
    }

    fn diff(&self, prev: &Reading, now: &Reading) -> ProcessSample {
        let total_d = now.total_cpu.saturating_sub(prev.total_cpu).max(1);
        let idle_d = now.idle_cpu.saturating_sub(prev.idle_cpu);
        let busy_d = total_d.saturating_sub(idle_d);
        let cores = u32::from(now.cores.max(1));
        let whole_cpu = u32::try_from((busy_d.saturating_mul(u64::from(cores * ONE_CORE))) / total_d)
            .unwrap_or(cores * ONE_CORE);

        let dt_ticks = (total_d / u64::from(cores)).max(1);
        let mut processes = Vec::with_capacity(now.procs.len());
        for (key, p) in &now.procs {
            let prev_ticks = prev.procs.get(key).map_or(p.cpu_ticks, |old| old.cpu_ticks);
            let proc_d = p.cpu_ticks.saturating_sub(prev_ticks);
            let cpu = u32::try_from((proc_d.saturating_mul(u64::from(ONE_CORE))) / dt_ticks).unwrap_or(0);
            let up = now.uptime_s.saturating_sub(p.started / self.ticks_per_sec);
            let kind = if p.pid == 1 || p.pid == self.own_pid {
                ProcessKind::Protected
            } else if p.uid == self.own_uid {
                ProcessKind::User
            } else {
                ProcessKind::System
            };
            let user = self
                .users
                .get(&p.uid)
                .cloned()
                .unwrap_or_else(|| p.uid.to_string());
            processes.push(MachineProcess {
                pid: p.pid,
                started: p.started,
                name: p.name.clone(),
                args: p.args.clone(),
                user,
                cpu,
                memory: p.rss_pages.saturating_mul(self.page_bytes),
                up,
                kind,
                more: ProcessNumbers {
                    cpu_time: Some(p.cpu_ticks.saturating_mul(MILLIS) / self.ticks_per_sec),
                    threads: Some(p.threads),
                    ..ProcessNumbers::default()
                },
            });
        }
        processes.sort_by(|a, b| b.cpu.cmp(&a.cpu).then_with(|| b.memory.cmp(&a.memory)));
        processes.truncate(PROCESSES_MAX);
        ProcessSample {
            cpu: whole_cpu,
            cores: now.cores,
            memory_used: now.mem_used,
            memory_total: now.mem_total,
            processes,
            reads: ProcessReads::default(),
        }
    }
}

/// Signals a process ONLY when owned by the current UID, not PID 1 / self, and
/// matching `started` (prevents PID-reuse races).
pub(crate) fn signal_own_process(pid: u32, started: u64, how: ProcessSignal) -> Result<(), SignalRefusal> {
    if pid <= 1 || pid == std::process::id() {
        return Err(SignalRefusal::Protected);
    }
    let dir = Path::new(PROC_ROOT).join(pid.to_string());
    let Ok(stat_raw) = fs::read_to_string(dir.join("stat")) else {
        return Err(SignalRefusal::Gone);
    };
    let Some((_, _, real_started, _, _)) = parse_stat(&stat_raw) else {
        return Err(SignalRefusal::Gone);
    };
    if real_started != started {
        return Err(SignalRefusal::Gone);
    }
    let own_uid = rustix::process::getuid().as_raw();
    if read_uid(&dir) != Some(own_uid) {
        return Err(SignalRefusal::Protected);
    }
    let raw_pid = i32::try_from(pid).map_err(|_| SignalRefusal::Failed)?;
    let rpid = rustix::process::Pid::from_raw(raw_pid).ok_or(SignalRefusal::Failed)?;
    let sig = match how {
        ProcessSignal::End => rustix::process::Signal::TERM,
        ProcessSignal::Kill => rustix::process::Signal::KILL,
    };
    match rustix::process::kill_process(rpid, sig) {
        Ok(()) => Ok(()),
        Err(rustix::io::Errno::SRCH) => Err(SignalRefusal::Gone),
        Err(rustix::io::Errno::PERM) => Err(SignalRefusal::Protected),
        Err(_) => Err(SignalRefusal::Failed),
    }
}

fn read_proc(root: &Path) -> Option<Reading> {
    let (total_cpu, idle_cpu, cores) = parse_proc_stat(&fs::read_to_string(root.join("stat")).ok()?);
    let (mem_total, mem_used) = parse_meminfo(&fs::read_to_string(root.join("meminfo")).ok()?);
    let uptime_s = fs::read_to_string(root.join("uptime"))
        .ok()
        .and_then(|s| {
            s.split_whitespace()
                .next()?
                .split('.')
                .next()?
                .parse::<u64>()
                .ok()
        })
        .unwrap_or(0);
    let mut procs = HashMap::new();
    let entries = fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else {
            continue;
        };
        let dir = entry.path();
        let Ok(stat_raw) = fs::read_to_string(dir.join("stat")) else {
            continue;
        };
        let Some((comm, cpu_ticks, started, rss_pages, threads)) = parse_stat(&stat_raw) else {
            continue;
        };
        let Some(uid) = read_uid(&dir) else { continue };
        let args = read_args(&dir);
        let name = process_text(&comm, PROCESS_NAME_MAX);
        procs.insert(
            (pid, started),
            ProcSnap {
                pid,
                started,
                cpu_ticks,
                threads,
                rss_pages,
                uid,
                name,
                args,
            },
        );
    }
    Some(Reading {
        total_cpu,
        idle_cpu,
        cores,
        uptime_s,
        mem_total,
        mem_used,
        procs,
    })
}

fn parse_proc_stat(text: &str) -> (u64, u64, u16) {
    let mut total = 0u64;
    let mut idle = 0u64;
    let mut cores = 0u16;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("cpu ") {
            let nums: Vec<u64> = rest
                .split_whitespace()
                .filter_map(|w| w.parse::<u64>().ok())
                .collect();
            total = nums.iter().copied().sum();
            idle = nums.get(3).copied().unwrap_or(0) + nums.get(4).copied().unwrap_or(0);
        } else if line.starts_with("cpu") && line.as_bytes().get(3).is_some_and(u8::is_ascii_digit) {
            cores = cores.saturating_add(1);
        }
    }
    (total, idle, cores.max(1))
}

fn parse_meminfo(text: &str) -> (u64, u64) {
    let mut total_kib = 0u64;
    let mut avail_kib = 0u64;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total_kib = first_u64(rest);
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            avail_kib = first_u64(rest);
        }
    }
    let total = total_kib.saturating_mul(1024);
    let avail = avail_kib.saturating_mul(1024);
    (total, total.saturating_sub(avail))
}

fn first_u64(s: &str) -> u64 {
    s.split_whitespace()
        .next()
        .and_then(|w| w.parse::<u64>().ok())
        .unwrap_or(0)
}

/// A `/proc/<pid>/stat` line, parsed by `procfs-core`: name, CPU ticks,
/// start, resident pages, threads.
fn parse_stat(raw: &str) -> Option<(String, u64, u64, u64, u32)> {
    let s = procfs_core::process::Stat::from_read(raw.as_bytes()).ok()?;
    let threads = u32::try_from(s.num_threads).ok()?;
    Some((
        s.comm,
        s.utime.saturating_add(s.stime),
        s.starttime,
        s.rss,
        threads,
    ))
}

/// Who runs the process: the owner of its `/proc` folder.
fn read_uid(dir: &Path) -> Option<u32> {
    use std::os::unix::fs::MetadataExt;
    fs::metadata(dir).ok().map(|m| m.uid())
}

fn read_args(dir: &Path) -> String {
    let Ok(bytes) = fs::read(dir.join("cmdline")) else {
        return String::new();
    };
    let mut parts = bytes.split(|&b| b == 0).filter(|s| !s.is_empty());
    let _exe = parts.next();
    let joined: Vec<String> = parts.map(|s| String::from_utf8_lossy(s).into_owned()).collect();
    process_text(&joined.join(" "), PROCESS_ARGS_MAX)
}

fn parse_passwd(raw: &str) -> HashMap<u32, String> {
    let mut map = HashMap::new();
    for line in raw.lines() {
        let mut cols = line.split(':');
        let Some(name) = cols.next() else { continue };
        let _pw = cols.next();
        if let Some(uid) = cols.next().and_then(|u| u.parse::<u32>().ok()) {
            map.insert(uid, name.to_owned());
        }
    }
    map
}
