//! Linux process resource usage from `/proc/<pid>/stat`, `/proc/<pid>/status`,
//! and `/proc/stat`: resident set size (`VmRSS`), CPU time (`utime + stime`),
//! and process start time (`btime + starttime`). Zero `unsafe`.

use std::fs;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Linux userspace clock ticks per second (`USER_HZ` on Linux `aarch64`/`x86_64`).
const USER_HZ: u64 = 100;
const NANOS_PER_TICK: u64 = 1_000_000_000 / USER_HZ;
const KIB: u64 = 1024;

/// What a process uses of this computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessUsage {
    /// Physical resident memory footprint in bytes (`VmRSS`).
    pub footprint: u64,
    /// CPU time it has had, user and system.
    pub cpu: Duration,
    /// When it started.
    pub started: Option<SystemTime>,
}

/// The process's usage now; none when it is gone (or not ours to read).
pub fn of(pid: u32) -> Option<ProcessUsage> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let (cpu_ticks, start_ticks) = parse_stat_ticks(&stat)?;
    let status = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let footprint = parse_vm_rss_bytes(&status).unwrap_or(0);
    let started = boot_time_secs().map(|btime| {
        let start_secs = start_ticks / USER_HZ;
        let rem_nanos = (start_ticks % USER_HZ).saturating_mul(NANOS_PER_TICK);
        UNIX_EPOCH + Duration::from_secs(btime.saturating_add(start_secs)) + Duration::from_nanos(rem_nanos)
    });
    Some(ProcessUsage {
        footprint,
        cpu: Duration::from_nanos(cpu_ticks.saturating_mul(NANOS_PER_TICK)),
        started,
    })
}

/// Parses `(utime + stime, starttime)` ticks from `/proc/<pid>/stat`.
/// Uses `rfind(')')` so process names containing spaces or parentheses parse cleanly.
fn parse_stat_ticks(stat: &str) -> Option<(u64, u64)> {
    let after_comm = stat.rsplit_once(')')?.1;
    let fields: Vec<&str> = after_comm.split_whitespace().collect();
    // After `)` the fields start at field #3 (`state`, index 0):
    // utime = field 14 -> index 11, stime = field 15 -> index 12, starttime = field 22 -> index 19.
    let utime: u64 = fields.get(11)?.parse().ok()?;
    let stime: u64 = fields.get(12)?.parse().ok()?;
    let starttime: u64 = fields.get(19)?.parse().ok()?;
    Some((utime.saturating_add(stime), starttime))
}

fn parse_vm_rss_bytes(status: &str) -> Option<u64> {
    status
        .lines()
        .find(|line| line.starts_with("VmRSS:"))?
        .split_whitespace()
        .nth(1)?
        .parse::<u64>()
        .ok()
        .map(|kib| kib.saturating_mul(KIB))
}

fn boot_time_secs() -> Option<u64> {
    let stat = fs::read_to_string("/proc/stat").ok()?;
    stat.lines()
        .find(|line| line.starts_with("btime "))?
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_stat_with_parens_and_spaces_in_comm() {
        let line = "42 (anclav (vmm) 1) S 1 42 42 0 -1 4194304 10 0 0 0 120 35 0 0 20 0 4 0 98765 0 0\n";
        assert_eq!(parse_stat_ticks(line), Some((155, 98765)));
    }

    #[test]
    fn parses_vm_rss_from_status() {
        let status = "Name:\tanclav-vmm\nVmSize:\t500000 kB\nVmRSS:\t  65536 kB\n";
        assert_eq!(parse_vm_rss_bytes(status), Some(65536 * KIB));
    }

    #[test]
    fn this_process_has_a_footprint_and_start_time() {
        let pid = std::process::id();
        let usage = of(pid).unwrap();
        assert!(usage.footprint > 1 << 20, "{usage:?}");
        let up = SystemTime::now().duration_since(usage.started.unwrap()).unwrap();
        assert!(up < Duration::from_secs(3600), "{up:?}");
        assert_eq!(of(u32::MAX), None);
    }
}
