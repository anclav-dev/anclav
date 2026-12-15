//! What the machines and the app use of this computer now: each running
//! machine's memory (its VMM's physical footprint, the number Activity Monitor
//! shows) and CPU, and the app's own. The page asks while it shows them (every
//! few seconds, never while hidden); nothing here runs on its own.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use anclav_domain::ProfileId;
use anclav_runtime_krun::{ProcessUsage, process_usage};
use serde::Serialize;
use tauri::AppHandle;

use crate::core::Core;
use crate::error::CommandResult;
use crate::machines::Machines;
use crate::off_main;

/// Maximum CPU percentage across all logical cores of this computer.
const PERCENT: f64 = 100.0;

/// Host logical CPU core count, at least one.
pub(crate) fn logical_cores() -> f64 {
    let cores = std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(1);
    f64::from(u32::try_from(cores).unwrap_or(u32::MAX))
}

/// Normalizes `cpu_delta` over `wall_secs` by `cores` logical CPUs, returning
/// a finite, clamped `0.0..=100.0` share of this computer's total CPU.
fn cpu_percent(cpu_delta: Duration, wall_secs: f64, cores: f64) -> Option<f64> {
    if !wall_secs.is_finite() || wall_secs <= 0.0 || !cores.is_finite() || cores <= 0.0 {
        return None;
    }
    let pct = (cpu_delta.as_secs_f64() / (wall_secs * cores)) * PERCENT;
    pct.is_finite().then(|| pct.clamp(0.0, PERCENT))
}

/// Drops non-finite CPU percentages (`NaN` / `inf`) and clamps finite values
/// to `0.0..=100.0`.
fn finite_cpu(cpu: Option<f64>) -> Option<f64> {
    cpu.filter(|v| v.is_finite()).map(|v| v.clamp(0.0, PERCENT))
}

/// Each process's CPU time when it was last read, to tell the share since.
#[derive(Debug)]
pub struct UsageMeter {
    last: Mutex<HashMap<u32, (Instant, Duration)>>,
    cores: f64,
}

impl Default for UsageMeter {
    fn default() -> Self {
        Self::with_cores(logical_cores())
    }
}

/// One process's (or a sum's) use now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UseView {
    pub memory: u64,
    /// Percent of this computer's total CPU (all logical cores, `0.0..=100.0`)
    /// since the last read; none on the first.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu: Option<f64>,
    /// How long the process has run (a machine: since it booted), in seconds;
    /// none for a sum.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub up: Option<u64>,
}

impl UseView {
    fn add(self, other: Self) -> Self {
        Self {
            memory: self.memory + other.memory,
            cpu: match (finite_cpu(self.cpu), finite_cpu(other.cpu)) {
                (Some(a), Some(b)) => Some((a + b).clamp(0.0, PERCENT)),
                (a, b) => a.or(b),
            },
            up: None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageView {
    /// Running machines by profile id.
    pub machines: BTreeMap<String, UseView>,
    pub app: UseView,
    pub total: UseView,
}

impl UsageMeter {
    /// Creates a meter normalizing CPU shares against `cores` logical CPUs
    /// (non-finite or `< 1.0` falls back safely to `1.0`).
    fn with_cores(cores: f64) -> Self {
        let cores = if cores.is_finite() && cores >= 1.0 {
            cores
        } else {
            1.0
        };
        Self {
            last: Mutex::new(HashMap::new()),
            cores,
        }
    }

    /// `usage` of process `pid` now, its total-CPU share since this meter last
    /// read it.
    pub fn view(&self, pid: u32, usage: ProcessUsage) -> UseView {
        let now = Instant::now();
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        let cpu = last.insert(pid, (now, usage.cpu)).and_then(|(at, had)| {
            let wall = now.duration_since(at).as_secs_f64();
            cpu_percent(usage.cpu.saturating_sub(had), wall, self.cores)
        });
        UseView {
            memory: usage.footprint,
            cpu,
            up: usage
                .started
                .and_then(|at| SystemTime::now().duration_since(at).ok())
                .map(|d| d.as_secs()),
        }
    }

    /// Forgets the processes not read this time (ended machines).
    pub(crate) fn keep_only(&self, pids: &[u32]) {
        self.last
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|pid, _| pids.contains(pid));
    }
}

/// Local profiles whose VMM may currently be running. Reads directly from the
/// kqueue-maintained `Machines` cache once initialized (zero `profile.json` I/O),
/// falling back to a full listing only before the first publish completes.
fn local_profile_ids(core: &Core, machines: &Machines) -> CommandResult<Vec<ProfileId>> {
    if let Some(ids) = machines.running_local_ids() {
        return Ok(ids);
    }
    Ok(core
        .profile_service()
        .list()?
        .into_iter()
        .filter(|p| p.location.is_local())
        .map(|p| p.id)
        .collect())
}

#[tauri::command]
pub async fn usage(app: AppHandle) -> CommandResult<UsageView> {
    off_main::run(app, |_, shared| {
        let core = &shared.core;
        let mut view = UsageView::default();
        let own = std::process::id();
        let mut read = vec![own];
        if let Some(u) = process_usage(own) {
            view.app = shared.usage.view(own, u);
        }
        for id in local_profile_ids(core, &shared.machines)? {
            if let Some((pid, u)) = core.runtime.local().usage(&id)? {
                read.push(pid);
                let one = shared.usage.view(pid, u);
                view.total = view.total.add(one);
                view.machines.insert(id.to_string(), one);
            }
        }
        view.total = view.total.add(view.app);
        shared.usage.keep_only(&read);
        Ok(view)
    })
    .await
}

/// What the profile's disk really takes on this computer (not its nominal
/// size), a stopped machine's too; none before the disk was made.
#[tauri::command]
pub async fn disk_use(app: AppHandle, id: String) -> CommandResult<Option<u64>> {
    off_main::run(app, move |_, shared| {
        let id = crate::views::profile_id(&id)?;
        Ok(shared.core.machines().disk_bytes(&id)?)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_is_normalized_across_logical_cores_and_clamped() {
        // 20 % of 1 core on a 10-core host is 2.0 % of total CPU.
        let ten_core = cpu_percent(Duration::from_millis(10), 0.05, 10.0).unwrap();
        assert!((ten_core - 2.0).abs() < 1e-9, "{ten_core}");

        // 100 % of 1 core on a 10-core host is 10.0 % of total CPU.
        let full_one_core = cpu_percent(Duration::from_millis(50), 0.05, 10.0).unwrap();
        assert!((full_one_core - 10.0).abs() < 1e-9, "{full_one_core}");

        // Oversubscribed spikes clamp cleanly at 100.0 %.
        let clamped = cpu_percent(Duration::from_millis(1200), 0.1, 10.0).unwrap();
        assert!((clamped - 100.0).abs() < 1e-9, "{clamped}");

        // Zero, negative, or non-finite inputs return None (never leak NaN/inf).
        assert_eq!(cpu_percent(Duration::from_millis(10), 0.0, 10.0), None);
        assert_eq!(cpu_percent(Duration::from_millis(10), f64::NAN, 10.0), None);
        assert_eq!(cpu_percent(Duration::from_millis(10), f64::INFINITY, 10.0), None);
        assert_eq!(cpu_percent(Duration::from_millis(10), 0.05, f64::NAN), None);
        assert_eq!(cpu_percent(Duration::from_millis(10), 0.05, f64::INFINITY), None);
        assert_eq!(cpu_percent(Duration::from_millis(10), 0.05, 0.0), None);

        // Non-finite cores in UsageMeter::with_cores fall back cleanly to 1.0.
        assert!((UsageMeter::with_cores(f64::NAN).cores - 1.0).abs() < 1e-9);
        assert!((UsageMeter::with_cores(f64::INFINITY).cores - 1.0).abs() < 1e-9);
        assert!((UsageMeter::with_cores(0.0).cores - 1.0).abs() < 1e-9);

        // Live meter on a 10-core host normalizes elapsed CPU time and forgets ended pids.
        let meter = UsageMeter::with_cores(10.0);
        let at = |cpu_ms| ProcessUsage {
            footprint: 7,
            cpu: Duration::from_millis(cpu_ms),
            started: Some(SystemTime::now()),
        };
        let first = meter.view(1, at(100));
        assert_eq!((first.memory, first.cpu), (7, None));
        std::thread::sleep(Duration::from_millis(50));
        let second = meter.view(1, at(125)).cpu.unwrap();
        assert!(second > 1.0 && second <= 5.0, "{second}");
        meter.keep_only(&[]);
        assert_eq!(meter.view(1, at(200)).cpu, None, "forgotten");
    }

    #[test]
    fn a_sum_has_a_cpu_share_when_any_part_has_one_and_clamps_to_hundred() {
        let a = UseView {
            memory: 1,
            cpu: Some(2.0),
            up: Some(5),
        };
        let b = UseView {
            memory: 3,
            ..UseView::default()
        };
        assert_eq!(
            a.add(b),
            UseView {
                memory: 4,
                cpu: Some(2.0),
                up: None,
            }
        );
        let hot = UseView {
            memory: 10,
            cpu: Some(70.0),
            up: None,
        };
        assert_eq!(hot.add(hot).cpu, Some(100.0));
        let nan = UseView {
            memory: 5,
            cpu: Some(f64::NAN),
            up: None,
        };
        assert_eq!(nan.add(a).cpu, Some(2.0));
        assert_eq!(nan.add(nan).cpu, None);
    }

    #[test]
    fn usage_reads_running_local_ids_from_initialized_machines_cache_without_disk_scan() {
        use anclav_app::RuntimeStatus;
        use anclav_domain::{Location, ServerId};
        use anclav_store_fs::{Layout, ProgramDirs, Vault};
        use rand::SeedableRng;
        use rand::rngs::StdRng;

        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
        let core = Core::new(
            layout,
            vault,
            std::path::PathBuf::new(),
            std::path::PathBuf::new(),
        );
        let mut rng = StdRng::seed_from_u64(11);
        let disk_profile = core.profile_service().create("OnDisk", &mut rng).unwrap();

        let machines = Machines::default();
        // Before rows are initialized, falls back to profile_service().list().
        assert_eq!(
            local_profile_ids(&core, &machines).unwrap(),
            vec![disk_profile.id.clone()]
        );

        // Once rows are initialized, usage reads strictly from the in-memory cache
        // and filters out stopped and server profiles without scanning disk.
        let running_local = crate::views::tests::profile("cached-run");
        let stopped_local = crate::views::tests::profile("cached-stop");
        let mut running_server = crate::views::tests::profile("cached-srv");
        running_server.location = Location::Server(ServerId::generate(&mut rng));
        let running_status = RuntimeStatus::Running {
            phase: anclav_app::MachinePhase::Ready,
            applied_revision: Some(1),
            error: None,
            exit: None,
            identity: None,
            network: None,
            projects: Vec::new(),
            browser: None,
            install: None,
            outdated: false,
            memory_given_back: 0,
            reach: anclav_app::MachineReach::Local,
            ports: vec![],
            idle: None,
        };
        let stopped_status = RuntimeStatus::Stopped {
            last: None,
            applied_revision: None,
            error: None,
            idle: false,
        };
        machines.seed_rows_for_tests(vec![
            (
                running_local.id.to_string(),
                machines.row_for_tests(&running_local, Ok(running_status.clone())),
            ),
            (
                stopped_local.id.to_string(),
                machines.row_for_tests(&stopped_local, Ok(stopped_status)),
            ),
            (
                running_server.id.to_string(),
                machines.row_for_tests(&running_server, Ok(running_status)),
            ),
        ]);
        assert_eq!(
            local_profile_ids(&core, &machines).unwrap(),
            vec![running_local.id]
        );
    }
}
