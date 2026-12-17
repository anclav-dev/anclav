//! Cross-platform OS resource probes and parsers for host pressure monitoring.
//!
//! Zero `unsafe`: uses `/usr/sbin/sysctl` on macOS, `/proc/pressure/*` +
//! `/proc/meminfo` + `/proc/loadavg` on Linux, `anclav_store_fs::diagnostics::volume_space`
//! (`rustix::fs::statvfs`) for disk space, and `UsageMeter` for local VMM usage.

use std::cmp::Ordering;
use std::sync::OnceLock;

use anclav_domain::ProfileId;
use anclav_store_fs::diagnostics::volume_space;

use crate::core::Core;
use crate::machines::Machines;
use crate::usage::UsageMeter;

use super::view::{HeavyMachineView, PressureLevel};

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct MemoryPsi {
    pub some_avg10: f64,
    pub full_avg10: f64,
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MemInfo {
    pub total_kib: u64,
    pub available_kib: u64,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) enum MemorySample {
    #[default]
    Unavailable,
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Direct(PressureLevel),
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Linux {
        psi: Option<MemoryPsi>,
        meminfo: Option<MemInfo>,
    },
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct CpuSample {
    pub psi_some_avg60: Option<f64>,
    pub load_per_core: Option<f64>,
    pub vmm_cpu_percent: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DiskSpace {
    pub total_bytes: u64,
    pub free_bytes: u64,
}

/// What part of this whole computer the running local machines take now.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct MachinesShare {
    /// Percent of all logical cores; none while any machine's CPU use is unread.
    pub cpu_percent: Option<f64>,
    /// Percent of physical memory; none when its size is unknown.
    pub memory_percent: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct PressureSample {
    pub memory: MemorySample,
    pub cpu: CpuSample,
    pub disk: Option<DiskSpace>,
    pub machines: MachinesShare,
    pub profiles: Vec<HeavyMachineView>,
}

const MAX_HEAVIEST_PROFILES: usize = 3;

/// Selects up to 3 heaviest local machines sorted by CPU when `cpu > memory`, else by RAM.
pub(crate) fn select_heaviest_profiles(
    memory: PressureLevel,
    cpu: PressureLevel,
    mut profiles: Vec<HeavyMachineView>,
) -> Vec<HeavyMachineView> {
    if memory == PressureLevel::None && cpu == PressureLevel::None {
        return Vec::new();
    }
    let by_cpu = cpu > memory;
    profiles.sort_by(|a, b| {
        let cpu_ord = cmp_cpu_desc(a.cpu_percent, b.cpu_percent);
        let mem_ord = b.memory_bytes.cmp(&a.memory_bytes);
        let primary = if by_cpu {
            cpu_ord.then(mem_ord)
        } else {
            mem_ord.then(cpu_ord)
        };
        primary.then_with(|| a.id.cmp(&b.id))
    });
    profiles.truncate(MAX_HEAVIEST_PROFILES);
    profiles
}

fn cmp_cpu_desc(a: Option<f64>, b: Option<f64>) -> Ordering {
    let norm = |v: Option<f64>| v.filter(|x| x.is_finite()).unwrap_or(-1.0);
    norm(b).total_cmp(&norm(a))
}

/// Collects one full host pressure sample (memory, CPU, disk, running local VMMs).
pub(crate) fn collect_sample(core: &Core, machines: &Machines, meter: &UsageMeter) -> PressureSample {
    let (profiles, vmm_cpu_percent) = sample_running_profiles(core, machines, meter);
    PressureSample {
        memory: read_memory_sample(),
        cpu: read_cpu_sample(vmm_cpu_percent),
        disk: read_disk_space(core),
        machines: machines_share(&profiles, total_memory_bytes()),
        profiles,
    }
}

/// Sums the machines' use into shares of the whole computer: CPU only when
/// every machine's use is known (none running is `0 %`), memory against
/// `total_memory` physical bytes.
pub(crate) fn machines_share(profiles: &[HeavyMachineView], total_memory: Option<u64>) -> MachinesShare {
    let cpu_percent = profiles
        .iter()
        .try_fold(0.0, |sum, m| m.cpu_percent.map(|pct| sum + pct))
        .map(|sum: f64| sum.clamp(0.0, 100.0));
    let memory = profiles
        .iter()
        .fold(0_u64, |sum, m| sum.saturating_add(m.memory_bytes));
    let memory_percent = total_memory.filter(|&total| total > 0).map(|total| {
        let permille = (u128::from(memory) * 1000 / u128::from(total)).min(1000);
        f64::from(u32::try_from(permille).unwrap_or(1000)) / 10.0
    });
    MachinesShare {
        cpu_percent,
        memory_percent,
    }
}

/// This computer's physical memory size, read once it is known.
fn total_memory_bytes() -> Option<u64> {
    static TOTAL: OnceLock<u64> = OnceLock::new();
    if let Some(&total) = TOTAL.get() {
        return Some(total);
    }
    let total = read_total_memory_bytes()?;
    Some(*TOTAL.get_or_init(|| total))
}

#[cfg(target_os = "macos")]
fn read_total_memory_bytes() -> Option<u64> {
    read_sysctl("hw.memsize")
        .and_then(|out| out.trim().parse::<u64>().ok())
        .filter(|&bytes| bytes > 0)
}

#[cfg(target_os = "linux")]
fn read_total_memory_bytes() -> Option<u64> {
    std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|text| parse_linux_meminfo(&text))
        .map(|info| info.total_kib.saturating_mul(1024))
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn read_total_memory_bytes() -> Option<u64> {
    None
}

fn sample_running_profiles(
    core: &Core,
    machines: &Machines,
    meter: &UsageMeter,
) -> (Vec<HeavyMachineView>, Option<f64>) {
    let entries = running_local_profiles(core, machines);
    let mut pids = Vec::with_capacity(entries.len());
    let mut profiles = Vec::with_capacity(entries.len());
    let mut cpu_sum: Option<f64> = None;

    for (id, name) in entries {
        let Ok(Some((pid, proc_usage))) = core.runtime.local().usage(&id) else {
            continue;
        };
        pids.push(pid);
        let view = meter.view(pid, proc_usage);
        if let Some(pct) = view.cpu.filter(|v| v.is_finite()) {
            cpu_sum = Some(cpu_sum.map_or(pct, |acc| acc + pct).clamp(0.0, 100.0));
        }
        profiles.push(HeavyMachineView {
            id: id.to_string(),
            name,
            memory_bytes: view.memory,
            cpu_percent: view.cpu.filter(|v| v.is_finite()),
        });
    }
    meter.keep_only(&pids);
    (profiles, cpu_sum)
}

fn running_local_profiles(core: &Core, machines: &Machines) -> Vec<(ProfileId, String)> {
    if let Some(list) = machines.running_local_profiles() {
        return list;
    }
    core.profile_service()
        .list()
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p.location.is_local())
        .map(|p| (p.id, p.name))
        .collect()
}

fn read_disk_space(core: &Core) -> Option<DiskSpace> {
    volume_space(core.layout.home()).map(|(total_bytes, free_bytes)| DiskSpace {
        total_bytes,
        free_bytes,
    })
}

#[cfg(target_os = "macos")]
fn read_sysctl(key: &str) -> Option<String> {
    use std::process::{Command, Stdio};

    let output = Command::new("/usr/sbin/sysctl")
        .args(["-n", key])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(target_os = "macos")]
fn read_memory_sample() -> MemorySample {
    read_sysctl("kern.memorystatus_vm_pressure_level")
        .and_then(|out| parse_macos_vm_pressure(&out))
        .map_or(MemorySample::Unavailable, MemorySample::Direct)
}

#[cfg(target_os = "linux")]
fn read_memory_sample() -> MemorySample {
    let psi = std::fs::read_to_string("/proc/pressure/memory")
        .ok()
        .and_then(|text| parse_linux_memory_psi(&text));
    let meminfo = std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|text| parse_linux_meminfo(&text));
    MemorySample::Linux { psi, meminfo }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn read_memory_sample() -> MemorySample {
    MemorySample::Unavailable
}

#[cfg(target_os = "macos")]
fn read_cpu_sample(vmm_cpu_percent: Option<f64>) -> CpuSample {
    let cores = crate::usage::logical_cores();
    let load_per_core = read_sysctl("vm.loadavg")
        .and_then(|out| parse_macos_loadavg(&out))
        .map(|load| load / cores);
    CpuSample {
        psi_some_avg60: None,
        load_per_core,
        vmm_cpu_percent,
    }
}

#[cfg(target_os = "linux")]
fn read_cpu_sample(vmm_cpu_percent: Option<f64>) -> CpuSample {
    let psi_some_avg60 = std::fs::read_to_string("/proc/pressure/cpu")
        .ok()
        .and_then(|text| parse_linux_cpu_psi(&text));
    let load_per_core = if psi_some_avg60.is_some() {
        None
    } else {
        let cores = crate::usage::logical_cores();
        std::fs::read_to_string("/proc/loadavg")
            .ok()
            .and_then(|text| parse_linux_loadavg(&text))
            .map(|load| load / cores)
    };
    CpuSample {
        psi_some_avg60,
        load_per_core,
        vmm_cpu_percent,
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn read_cpu_sample(vmm_cpu_percent: Option<f64>) -> CpuSample {
    CpuSample {
        psi_some_avg60: None,
        load_per_core: None,
        vmm_cpu_percent,
    }
}

/// Parses `/usr/sbin/sysctl -n kern.memorystatus_vm_pressure_level` (`1`/`2`/`4`).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn parse_macos_vm_pressure(output: &str) -> Option<PressureLevel> {
    match output.trim().parse::<u32>().ok()? {
        1 => Some(PressureLevel::None),
        2 => Some(PressureLevel::Elevated),
        4 => Some(PressureLevel::Severe),
        _ => None,
    }
}

/// Parses the 1-minute load average from `/usr/sbin/sysctl -n vm.loadavg` (`{ 2.14 1.98 1.72 }`).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn parse_macos_loadavg(output: &str) -> Option<f64> {
    let trimmed = output.trim().trim_matches(['{', '}']).trim();
    trimmed
        .split_whitespace()
        .next()?
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0.0)
}

/// Parses Linux `/proc/loadavg` 1-minute load average.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn parse_linux_loadavg(output: &str) -> Option<f64> {
    output
        .split_whitespace()
        .next()?
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0.0)
}

/// Parses Linux `/proc/pressure/memory` (`some avg10`, `full avg10`).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn parse_linux_memory_psi(text: &str) -> Option<MemoryPsi> {
    let some = parse_psi_metric(text, "some", "avg10");
    let full = parse_psi_metric(text, "full", "avg10");
    if some.is_none() && full.is_none() {
        return None;
    }
    Some(MemoryPsi {
        some_avg10: some.unwrap_or(0.0),
        full_avg10: full.unwrap_or(0.0),
    })
}

/// Parses Linux `/proc/pressure/cpu` (`some avg60`).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn parse_linux_cpu_psi(text: &str) -> Option<f64> {
    parse_psi_metric(text, "some", "avg60")
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_psi_metric(text: &str, kind: &str, field: &str) -> Option<f64> {
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        if parts.next() != Some(kind) {
            continue;
        }
        for token in parts {
            if let Some((k, v)) = token.split_once('=')
                && k == field
            {
                return v.parse::<f64>().ok().filter(|n| n.is_finite() && *n >= 0.0);
            }
        }
    }
    None
}

/// Parses Linux `/proc/meminfo` for `MemTotal` and `MemAvailable` (in KiB).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn parse_linux_meminfo(text: &str) -> Option<MemInfo> {
    let mut total_kib = None;
    let mut available_kib = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total_kib = rest.split_whitespace().next().and_then(|v| v.parse().ok());
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            available_kib = rest.split_whitespace().next().and_then(|v| v.parse().ok());
        }
    }
    let total_kib = total_kib.filter(|&t| t > 0)?;
    let available_kib = available_kib?;
    Some(MemInfo {
        total_kib,
        available_kib,
    })
}
