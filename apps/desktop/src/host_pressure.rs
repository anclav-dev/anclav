//! Host RAM, CPU, and disk resource pressure monitoring (Stage 3A).
//!
//! Evaluated strictly on-demand when the visible main window invokes
//! `host_pressure` (cached for 5 seconds so rapid calls never spawn duplicate
//! `sysctl` subprocesses) — no background polling thread and zero `unsafe`.

#[path = "host_pressure_probe.rs"]
mod probe;

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::AppHandle;

use crate::core::Core;
use crate::error::CommandResult;
use crate::machines::Machines;
use crate::off_main;
use crate::usage::UsageMeter;

use probe::{CpuSample, DiskSpace, MemInfo, MemoryPsi, MemorySample, PressureSample};

const CACHE_TTL: Duration = Duration::from_secs(5);
const CACHE_TTL_MS: u64 = 5_000;
const CPU_STREAK_MAX_GAP_MS: u64 = 60_000;
const CPU_SEVERE_CONFIRM_SAMPLES: u8 = 2;

const MIB: u64 = 1 << 20;
const GIB: u64 = 1 << 30;
const DISK_COARSE_STEP_BYTES: u64 = 64 * MIB;

const DISK_SEVERE_ENTER: (u64, u128) = (4 * GIB, 4);
const DISK_SEVERE_CLEAR: (u64, u128) = (5 * GIB, 5);
const DISK_ELEVATED_ENTER: (u64, u128) = (10 * GIB, 8);
const DISK_ELEVATED_CLEAR: (u64, u128) = (12 * GIB, 10);

const MEM_SEVERE_ENTER_PERMILLE: u128 = 50;
const MEM_SEVERE_CLEAR_PERMILLE: u128 = 65;
const MEM_ELEVATED_ENTER_PERMILLE: u128 = 100;
const MEM_ELEVATED_CLEAR_PERMILLE: u128 = 120;
const PSI_MEM_FULL_SEVERE: (f64, f64) = (10.0, 6.0);
const PSI_MEM_SOME_ELEVATED: (f64, f64) = (20.0, 12.0);

#[derive(Clone, Copy)]
struct Threshold {
    elev: (f64, f64),
    sev: (f64, f64),
}

impl Threshold {
    const fn new(elev: (f64, f64), sev: (f64, f64)) -> Self {
        Self { elev, sev }
    }

    fn classify(self, prev: PressureLevel, value: f64) -> PressureLevel {
        if !value.is_finite() || value < 0.0 {
            return PressureLevel::None;
        }
        if value >= band(prev == PressureLevel::Severe, self.sev.1, self.sev.0) {
            PressureLevel::Severe
        } else if value >= band(prev >= PressureLevel::Elevated, self.elev.1, self.elev.0) {
            PressureLevel::Elevated
        } else {
            PressureLevel::None
        }
    }
}

const PSI_CPU: Threshold = Threshold::new((25.0, 18.0), (50.0, 40.0));
const LOAD_CPU: Threshold = Threshold::new((1.5, 1.2), (2.2, 1.8));
const VMM_CPU: Threshold = Threshold::new((85.0, 75.0), (92.0, 86.0));

fn band<T: Copy>(active: bool, clear: T, enter: T) -> T {
    if active { clear } else { enter }
}

/// Host pressure severity for a single resource dimension.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PressureLevel {
    #[default]
    None,
    Elevated,
    Severe,
}

/// One running local machine contributing to current host pressure.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeavyMachineView {
    pub id: String,
    pub name: String,
    pub memory_bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu_percent: Option<f64>,
}

/// Unix-millisecond timestamps when each resource dimension entered `Severe`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SevereSinceView {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk: Option<u64>,
}

/// Snapshot of current host resource pressure returned by `host_pressure`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostPressureView {
    pub memory: PressureLevel,
    pub cpu: PressureLevel,
    pub disk: PressureLevel,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk_free_bytes: Option<u64>,
    pub heaviest_profiles: Vec<HeavyMachineView>,
    pub severe_since: SevereSinceView,
}

/// Pure hysteresis and `severe_since` state machine for host pressure samples.
#[derive(Debug, Default)]
pub(crate) struct PressureState {
    memory: PressureLevel,
    cpu: PressureLevel,
    disk: PressureLevel,
    cpu_severe_streak: u8,
    last_sample_ms: Option<u64>,
    severe_since: SevereSinceView,
}

impl PressureState {
    pub(crate) fn apply(&mut self, sample: PressureSample, now_ms: u64) -> HostPressureView {
        if let Some(last_ms) = self.last_sample_ms
            && now_ms
                .checked_sub(last_ms)
                .is_none_or(|gap| gap > CPU_STREAK_MAX_GAP_MS)
        {
            self.cpu_severe_streak = 0;
        }
        self.last_sample_ms = Some(now_ms);

        let memory = classify_memory(self.memory, sample.memory);
        let raw_cpu = classify_cpu_raw(self.cpu, sample.cpu);
        let cpu = if raw_cpu == PressureLevel::Severe {
            self.cpu_severe_streak = self.cpu_severe_streak.saturating_add(1);
            if self.cpu_severe_streak >= CPU_SEVERE_CONFIRM_SAMPLES {
                PressureLevel::Severe
            } else {
                PressureLevel::Elevated
            }
        } else {
            self.cpu_severe_streak = 0;
            raw_cpu
        };
        let disk = classify_disk(self.disk, sample.disk);

        self.memory = memory;
        self.cpu = cpu;
        self.disk = disk;
        self.severe_since.memory = update_severe_since(self.severe_since.memory, memory, now_ms);
        self.severe_since.cpu = update_severe_since(self.severe_since.cpu, cpu, now_ms);
        self.severe_since.disk = update_severe_since(self.severe_since.disk, disk, now_ms);

        let disk_free_bytes = if disk == PressureLevel::None {
            None
        } else {
            sample.disk.map(|d| round_coarse_bytes(d.free_bytes))
        };
        let heaviest_profiles = probe::select_heaviest_profiles(memory, cpu, sample.profiles);

        HostPressureView {
            memory,
            cpu,
            disk,
            disk_free_bytes,
            heaviest_profiles,
            severe_since: self.severe_since.clone(),
        }
    }
}

#[derive(Debug, Clone)]
struct CachedView {
    at: Instant,
    at_ms: u64,
    view: HostPressureView,
}

#[derive(Debug, Default)]
struct TrackerInner {
    state: PressureState,
    epoch: u64,
    cached: Option<CachedView>,
}

/// On-demand host pressure tracker stored in `Shared`.
#[derive(Debug, Default)]
pub struct PressureTracker {
    /// Serializes OS sampling so concurrent requests share one cache fill.
    sampling: Mutex<()>,
    inner: Mutex<TrackerInner>,
    meter: UsageMeter,
}

impl PressureTracker {
    /// Drops any cached snapshot and advances the epoch so an in-flight sample
    /// cannot repopulate the cache with stale data after a machine stops.
    pub fn invalidate(&self) {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        inner.epoch = inner.epoch.wrapping_add(1);
        inner.cached = None;
    }

    /// Returns a cached snapshot if fresh (`< 5s` on both monotonic and wall clocks),
    /// otherwise samples host memory, CPU, disk, and running local machines.
    pub fn sample(&self, core: &Core, machines: &Machines) -> HostPressureView {
        if let Some(view) = self.cached_view(unix_now_ms()) {
            return view;
        }
        let _sampling = self.sampling.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(view) = self.cached_view(unix_now_ms()) {
            return view;
        }
        let start_epoch = self.inner.lock().unwrap_or_else(PoisonError::into_inner).epoch;

        let sample = probe::collect_sample(core, machines, &self.meter);
        let now_ms = unix_now_ms();
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        let view = inner.state.apply(sample, now_ms);
        if inner.epoch == start_epoch {
            inner.cached = Some(CachedView {
                at: Instant::now(),
                at_ms: now_ms,
                view: view.clone(),
            });
        }
        view
    }

    fn cached_view(&self, now_ms: u64) -> Option<HostPressureView> {
        let inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        let entry = inner.cached.as_ref()?;
        (cache_wall_fresh(entry.at_ms, now_ms) && entry.at.elapsed() < CACHE_TTL).then(|| entry.view.clone())
    }
}

pub(crate) fn cache_wall_fresh(at_ms: u64, now_ms: u64) -> bool {
    now_ms
        .checked_sub(at_ms)
        .is_some_and(|delta| delta < CACHE_TTL_MS)
}

#[tauri::command]
pub async fn host_pressure(app: AppHandle) -> CommandResult<HostPressureView> {
    off_main::run(app, |_, shared| {
        Ok(shared.pressure.sample(&shared.core, &shared.machines))
    })
    .await
}

fn update_severe_since(current: Option<u64>, level: PressureLevel, now_ms: u64) -> Option<u64> {
    (level == PressureLevel::Severe).then(|| current.unwrap_or(now_ms))
}

fn unix_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn round_coarse_bytes(bytes: u64) -> u64 {
    if bytes >= DISK_COARSE_STEP_BYTES {
        (bytes / DISK_COARSE_STEP_BYTES) * DISK_COARSE_STEP_BYTES
    } else {
        bytes
    }
}

fn classify_memory(prev: PressureLevel, sample: MemorySample) -> PressureLevel {
    match sample {
        MemorySample::Unavailable => PressureLevel::None,
        MemorySample::Direct(level) => level,
        MemorySample::Linux { psi, meminfo } => classify_linux_memory(prev, psi, meminfo),
    }
}

pub(crate) fn classify_linux_memory(
    prev: PressureLevel,
    psi: Option<MemoryPsi>,
    meminfo: Option<MemInfo>,
) -> PressureLevel {
    let mem_level = meminfo.map_or(PressureLevel::None, |info| {
        if info.total_kib == 0 {
            return PressureLevel::None;
        }
        let avail = u128::from(info.available_kib) * 1000;
        let total = u128::from(info.total_kib);
        let sev = band(
            prev == PressureLevel::Severe,
            MEM_SEVERE_CLEAR_PERMILLE,
            MEM_SEVERE_ENTER_PERMILLE,
        );
        let elev = band(
            prev >= PressureLevel::Elevated,
            MEM_ELEVATED_CLEAR_PERMILLE,
            MEM_ELEVATED_ENTER_PERMILLE,
        );
        if avail < total * sev {
            PressureLevel::Severe
        } else if avail < total * elev {
            PressureLevel::Elevated
        } else {
            PressureLevel::None
        }
    });

    let psi_level = psi.map_or(PressureLevel::None, |p| {
        let sev = band(
            prev == PressureLevel::Severe,
            PSI_MEM_FULL_SEVERE.1,
            PSI_MEM_FULL_SEVERE.0,
        );
        let elev = band(
            prev >= PressureLevel::Elevated,
            PSI_MEM_SOME_ELEVATED.1,
            PSI_MEM_SOME_ELEVATED.0,
        );
        if p.full_avg10.is_finite() && p.full_avg10 >= sev {
            PressureLevel::Severe
        } else if p.some_avg10.is_finite() && p.some_avg10 >= elev {
            PressureLevel::Elevated
        } else {
            PressureLevel::None
        }
    });

    mem_level.max(psi_level)
}

fn classify_cpu_raw(prev: PressureLevel, sample: CpuSample) -> PressureLevel {
    let host_level = if let Some(avg60) = sample.psi_some_avg60 {
        PSI_CPU.classify(prev, avg60)
    } else if let Some(load) = sample.load_per_core {
        LOAD_CPU.classify(prev, load)
    } else {
        PressureLevel::None
    };
    let vmm_level = sample
        .vmm_cpu_percent
        .map_or(PressureLevel::None, |pct| VMM_CPU.classify(prev, pct));
    host_level.max(vmm_level)
}

pub(crate) fn classify_disk(prev: PressureLevel, disk: Option<DiskSpace>) -> PressureLevel {
    let Some(DiskSpace {
        total_bytes,
        free_bytes,
    }) = disk
    else {
        return PressureLevel::None;
    };
    if total_bytes == 0 {
        return PressureLevel::None;
    }
    let (sev_bytes, sev_pct) = band(
        prev == PressureLevel::Severe,
        DISK_SEVERE_CLEAR,
        DISK_SEVERE_ENTER,
    );
    if below_disk_limit(free_bytes, total_bytes, sev_bytes, sev_pct) {
        return PressureLevel::Severe;
    }
    let (elev_bytes, elev_pct) = band(
        prev >= PressureLevel::Elevated,
        DISK_ELEVATED_CLEAR,
        DISK_ELEVATED_ENTER,
    );
    if below_disk_limit(free_bytes, total_bytes, elev_bytes, elev_pct) {
        PressureLevel::Elevated
    } else {
        PressureLevel::None
    }
}

fn below_disk_limit(free: u64, total: u64, min_bytes: u64, min_percent: u128) -> bool {
    free < min_bytes || (total > 0 && u128::from(free) * 100 < u128::from(total) * min_percent)
}

#[cfg(test)]
#[path = "host_pressure_tests.rs"]
mod tests;
