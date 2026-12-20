//! What the machines and the app use of this computer now: each running
//! machine's memory (its VMM's physical footprint, the number Activity Monitor
//! shows) and CPU, and the app's own. The page asks while it shows them (every
//! few seconds, never while hidden); a light sampler also reads the running
//! machines every 2 s (`start_sampler`) so each one's history is kept whether
//! a page shows it or not — nothing with no machine running.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use anclav_domain::ProfileId;
use anclav_runtime_krun::{ProcessUsage, process_usage};
use serde::Serialize;
use tauri::Manager;
use crate::AppHandle;

#[path = "usage_history.rs"]
mod history;

pub use self::history::UsageSample;

use crate::core::Core;
use crate::error::CommandResult;
use crate::machines::Machines;
use crate::off_main;

/// Maximum CPU percentage across all logical cores of this computer.
const PERCENT: f64 = 100.0;

/// Host logical CPU core count, at least one.
pub(crate) fn logical_core_count() -> u32 {
    let cores = std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(1);
    u32::try_from(cores).unwrap_or(u32::MAX)
}

/// [`logical_core_count`] as the meter's scale.
pub(crate) fn logical_cores() -> f64 {
    f64::from(logical_core_count())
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
    /// The app's own last reading, kept separate so VMM PID pruning never drops it.
    own_last: Mutex<Option<(Instant, Duration)>>,
    /// Serializes machine fleet reads and caches the last result for [`history::MIN_STEP`].
    sampled: Mutex<Option<(Instant, BTreeMap<String, UseView>)>>,
    /// Each running machine's recent use, for charts (`usage_history`).
    history: history::Histories,
    cores: f64,
    /// A share averaged over longer than this says nothing of now: none.
    max_window: Option<Duration>,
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
    /// This computer's logical cores: each `cpu` is a share of all of them
    /// (the page cannot count them itself: its engine caps what it reports).
    pub cores: u32,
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
            own_last: Mutex::new(None),
            sampled: Mutex::new(None),
            history: history::Histories::default(),
            cores,
            max_window: None,
        }
    }

    /// A meter whose share is none when its last read of a process is more
    /// than `window` ago (the page was hidden meanwhile): a long average is
    /// not the share now.
    pub(crate) fn with_max_window(window: Duration) -> Self {
        Self {
            max_window: Some(window),
            ..Self::default()
        }
    }

    fn cpu_since(&self, prev: Option<(Instant, Duration)>, now: Instant, cpu: Duration) -> Option<f64> {
        prev.and_then(|(at, had)| {
            let window = now.duration_since(at);
            if self.max_window.is_some_and(|max| window > max) {
                return None;
            }
            cpu_percent(cpu.saturating_sub(had), window.as_secs_f64(), self.cores)
        })
    }

    fn use_view(&self, prev: Option<(Instant, Duration)>, now: Instant, usage: ProcessUsage) -> UseView {
        UseView {
            memory: usage.footprint,
            cpu: self.cpu_since(prev, now, usage.cpu),
            up: usage
                .started
                .and_then(|at| SystemTime::now().duration_since(at).ok())
                .map(|d| d.as_secs()),
        }
    }

    /// `usage` of process `pid` now, its total-CPU share since this meter last
    /// read it.
    pub fn view(&self, pid: u32, usage: ProcessUsage) -> UseView {
        self.view_at(pid, usage, Instant::now())
    }

    fn view_at(&self, pid: u32, usage: ProcessUsage, now: Instant) -> UseView {
        let prev = self
            .last
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(pid, (now, usage.cpu));
        self.use_view(prev, now, usage)
    }

    /// `usage` of the desktop app's own process, tracked apart from VMM PIDs so
    /// [`Self::keep_only`] never forgets it.
    fn view_own(&self, usage: ProcessUsage) -> UseView {
        let now = Instant::now();
        let prev = self
            .own_last
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replace((now, usage.cpu));
        self.use_view(prev, now, usage)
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

/// Reads each running machine's use now (its VMM process, nothing in the
/// guest) and keeps it: what the page's `usage` and the background sampler
/// both do. Serialized and cached for [`history::MIN_STEP`] so concurrent
/// callers never alias on micro-windows or roll back `UsageMeter::last`.
fn read_machines(shared: &crate::Shared) -> CommandResult<BTreeMap<String, UseView>> {
    let core = &shared.core;
    let clock = || history::When {
        mono: Instant::now(),
        wall_ms: now_ms(),
    };
    shared.usage.sample_with(clock, || {
        let mut found = Vec::new();
        for id in local_profile_ids(core, &shared.machines)? {
            // Skip transient errors for individual machines starting or stopping.
            if let Ok(Some((pid, u))) = core.runtime.local().usage(&id) {
                found.push((id.to_string(), pid, u));
            }
        }
        Ok(found)
    })
}

impl UsageMeter {
    /// Serializes reading all running machines and caches the result for
    /// [`history::MIN_STEP`], preventing micro-window aliasing across callers.
    fn sample_with<C, F>(&self, clock: C, read_now: F) -> CommandResult<BTreeMap<String, UseView>>
    where
        C: FnOnce() -> history::When,
        F: FnOnce() -> CommandResult<Vec<(String, u32, ProcessUsage)>>,
    {
        let mut sampled = self.sampled.lock().unwrap_or_else(PoisonError::into_inner);
        let at = clock();
        if let Some((prev_at, prev_view)) = sampled.as_ref()
            && at.mono.saturating_duration_since(*prev_at) < history::MIN_STEP
        {
            return Ok(prev_view.clone());
        }
        let found = read_now()?;
        let view = self.keep(found, at);
        *sampled = Some((at.mono, view.clone()));
        Ok(view)
    }

    /// The running machines' readings now, `(profile id, VMM pid, usage)`:
    /// each one's share, added to its history and to their sum, the machines
    /// and VMM PIDs not among them forgotten.
    fn keep(&self, found: Vec<(String, u32, ProcessUsage)>, at: history::When) -> BTreeMap<String, UseView> {
        let mut machines = BTreeMap::new();
        let mut sum = UseView::default();
        let mut pids = Vec::with_capacity(found.len());
        for (id, pid, u) in found {
            let one = self.view_at(pid, u, at.mono);
            self.history.record(&id, pid, one, at);
            sum = sum.add(one);
            machines.insert(id, one);
            pids.push(pid);
        }
        self.keep_only(&pids);
        let running: Vec<String> = machines.keys().cloned().collect();
        self.history.keep_only(&running);
        self.history.record_totals(sum, running.len(), at);
        machines
    }
}

/// How often the background sampler reads the running machines.
const SAMPLE_EVERY: Duration = Duration::from_secs(2);

/// One tick of the background sampler: reads while machines run, and records a
/// final zero sample once the last machine stops with no UI open.
fn sampler_step(
    had_running: &mut bool,
    running_now: bool,
    read: impl FnOnce() -> CommandResult<BTreeMap<String, UseView>>,
) {
    if running_now {
        *had_running = true;
        let _ = read();
    } else if *had_running
        && let Ok(machines) = read()
        && machines.is_empty()
    {
        *had_running = false;
    }
}

/// Keeps every running machine's history whether or not a page shows it, so
/// any chart opened later is full at once: every [`SAMPLE_EVERY`] it reads
/// what `usage` reads — each VMM process's footprint and CPU time, a syscall
/// per machine, no work in the guest. With no machine running it reads
/// nothing (the cached list says so, no disk, no process), recording one final
/// zero sample when the last machine stops.
pub fn start_sampler(app: AppHandle) {
    std::thread::spawn(move || {
        let mut had_running = false;
        loop {
            std::thread::sleep(SAMPLE_EVERY);
            let shared = app.state::<crate::Shared>();
            let running_now = shared
                .machines
                .running_local_ids()
                .is_some_and(|ids| !ids.is_empty());
            sampler_step(&mut had_running, running_now, || read_machines(&shared));
        }
    });
}

#[tauri::command]
pub async fn usage(app: AppHandle) -> CommandResult<UsageView> {
    off_main::run(app, |_, shared| {
        let mut view = UsageView {
            cores: logical_core_count(),
            ..UsageView::default()
        };
        let own = std::process::id();
        if let Some(u) = process_usage(own) {
            view.app = shared.usage.view_own(u);
        }
        let machines = read_machines(shared)?;
        for one in machines.values() {
            view.total = view.total.add(*one);
        }
        view.machines = machines;
        view.total = view.total.add(view.app);
        Ok(view)
    })
    .await
}

/// Milliseconds since 1970: the time a chart draws.
fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// A running machine's use over the last minutes (`usage_history`), or with
/// no `id` all running machines together, oldest first: what the charts show
/// as they open.
#[tauri::command]
pub async fn usage_history(
    app: AppHandle,
    window: crate::WebviewWindow,
    id: Option<String>,
) -> CommandResult<Vec<UsageSample>> {
    // A process window reads its own machine's history only (never the fleet sum or another profile).
    if crate::process_window::profile_of(window.label()).is_some() {
        let Some(ref target) = id else {
            return Err(crate::error::CommandError::new(crate::error::Code::Internal));
        };
        crate::process_window::may_watch(window.label(), target)?;
    }
    off_main::run(app, move |_, shared| {
        Ok(shared.usage.history.of(id.as_deref(), Instant::now(), now_ms()))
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
#[path = "usage_tests.rs"]
mod tests;
