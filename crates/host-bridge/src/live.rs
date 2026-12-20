//! Shared live state of a running machine's computer-tools bridge (ADR 0038):
//! project allowlist, enabled tools, read-only roots, session grants, and mode/stop flag.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fmt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};

use anclav_domain::{Grant, HostBuildMode, ToolAskKind, ToolRun};
use anclav_host_build::TrustBaseline;
use anclav_vmm_protocol::{EnabledToolSpec, HostBuildSpec, ProjectSpec};

use crate::asks::{MAX_DENIED_ENABLES, PendingAsk};
use crate::{BridgeObserver, NoopObserver};

/// Live project allowlist shared between the bridge and its controller.
pub type ProjectAllowlist = Arc<RwLock<BTreeMap<String, PathBuf>>>;

/// Maximum project names listed in an unknown-project refusal.
const MAX_LISTED_PROJECTS: usize = 16;

/// Neutral, actionable refusal when a requested project is not in the live allowlist.
pub(crate) fn unknown_project_reason(allowlist: &ProjectAllowlist) -> String {
    let guard = allowlist.read().unwrap_or_else(PoisonError::into_inner);
    if guard.is_empty() {
        return "unknown project: no synced project folders are connected; ask the user to attach a project folder in Projects first".to_owned();
    }
    let total = guard.len();
    let mut names: Vec<String> = guard
        .keys()
        .take(MAX_LISTED_PROJECTS)
        .map(|k| k.chars().filter(|c| !c.is_control()).collect())
        .collect();
    if total > MAX_LISTED_PROJECTS {
        names.push("...".to_owned());
    }
    format!("unknown project: available synced projects: {}", names.join(", "))
}

/// Replaces `allowlist` from an updated list of [`ProjectSpec`]s.
///
/// Detached projects are removed immediately; newly attached projects take effect
/// without restarting the machine.
pub fn replace_projects(allowlist: &ProjectAllowlist, projects: &[ProjectSpec]) {
    let next: BTreeMap<String, PathBuf> = projects
        .iter()
        .map(|p| (p.name.clone(), p.host_path.clone()))
        .collect();
    *allowlist.write().unwrap_or_else(PoisonError::into_inner) = next;
}

#[derive(Debug)]
pub(crate) struct LiveTools {
    pub(crate) enabled_tools: Vec<EnabledToolSpec>,
    pub(crate) read_roots: Vec<PathBuf>,
    pub(crate) tools_gen: u64,
    /// Tool ids granted for this session mapped to the on-disk [`Grant`] observed when granted
    /// (`None` when `permissions.json` was absent).
    pub(crate) session_grants: HashMap<String, Option<Grant>>,
    pub(crate) denied_enables: HashSet<String>,
    pub(crate) approved_baselines: HashMap<String, TrustBaseline>,
    pub(crate) pending_asks: HashMap<String, PendingAsk>,
    pub(crate) runs: VecDeque<ToolRun>,
    pub(crate) next_ask_seq: u64,
    pub(crate) next_run_seq: u64,
}

/// Shared live state of a running machine's computer-tools bridge.
#[derive(Clone)]
pub struct Live {
    pub projects: ProjectAllowlist,
    pub(crate) profile_id: String,
    pub(crate) stopped: Arc<AtomicBool>,
    booted: HostBuildMode,
    pub(crate) observer: Arc<dyn BridgeObserver>,
    tools: Arc<Mutex<LiveTools>>,
}

impl fmt::Debug for Live {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Live")
            .field("profile_id", &self.profile_id)
            .field("booted", &self.booted)
            .field("stopped", &self.is_stopped())
            .finish_non_exhaustive()
    }
}

impl Live {
    /// Creates live state for `spec` with a [`NoopObserver`].
    pub fn new(spec: &HostBuildSpec) -> Self {
        Self::with_observer(spec, Arc::new(NoopObserver))
    }

    /// Creates live state wired to `observer` for ask/run change notifications and diagnostics.
    pub fn with_observer(spec: &HostBuildSpec, observer: Arc<dyn BridgeObserver>) -> Self {
        Self {
            projects: Arc::new(RwLock::new(spec.projects.clone())),
            profile_id: spec.profile_id.clone(),
            stopped: Arc::new(AtomicBool::new(false)),
            booted: spec.effective_mode(),
            observer,
            tools: Arc::new(Mutex::new(LiveTools {
                enabled_tools: spec.enabled_tools.clone(),
                read_roots: spec.read_roots.clone(),
                tools_gen: 0,
                session_grants: HashMap::new(),
                denied_enables: HashSet::new(),
                approved_baselines: HashMap::new(),
                pending_asks: HashMap::new(),
                runs: VecDeque::new(),
                next_ask_seq: 0,
                next_run_seq: 0,
            })),
        }
    }

    pub(crate) fn lock_tools(&self) -> MutexGuard<'_, LiveTools> {
        self.tools.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn log(&self, message: &str) {
        self.observer.on_log(message);
    }

    /// Returns whether the bridge is currently stopped.
    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }

    /// Marks the bridge stopped and drains pending asks so waiters wake immediately.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
        self.clear_pending_asks();
    }

    /// Updates the bridge's mode; switching away from the booted mode stops the bridge
    /// and clears open asks, while switching back resumes it.
    pub fn set_mode(&self, mode: HostBuildMode) {
        let stop = mode != self.booted;
        if self.stopped.swap(stop, Ordering::AcqRel) != stop {
            if stop {
                self.clear_pending_asks();
            }
            self.log(if stop {
                "host-build: stopped, its mode changed"
            } else {
                "host-build: resumed"
            });
        }
    }

    /// The flag a run watches to end at once.
    pub(crate) fn stop_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.stopped)
    }

    /// Replaces the live project map directly.
    pub fn set_projects(&self, projects: BTreeMap<String, PathBuf>) {
        *self.projects.write().unwrap_or_else(PoisonError::into_inner) = projects;
    }

    /// Replaces the live project allowlist from an updated list of [`ProjectSpec`]s.
    pub fn replace_projects(&self, projects: &[ProjectSpec]) {
        replace_projects(&self.projects, projects);
    }

    /// Looks up an enabled tool by guest-visible program name.
    pub(crate) fn lookup_enabled_tool(&self, program: &str) -> Option<EnabledToolSpec> {
        self.lock_tools()
            .enabled_tools
            .iter()
            .find(|tool| tool.name == program)
            .cloned()
    }

    /// Plain names of the currently enabled tools.
    pub fn tool_names(&self) -> Vec<String> {
        self.lock_tools()
            .enabled_tools
            .iter()
            .map(|tool| tool.name.clone())
            .collect()
    }

    /// Snapshot of currently configured read-only library/SDK roots.
    pub(crate) fn read_roots(&self) -> Vec<PathBuf> {
        self.lock_tools().read_roots.clone()
    }

    /// Replaces the live enabled tools and read-only roots, cancelling any open `Run` asks
    /// for removed tools, and returns `(generation, names)` for `HostMessage::ComputerTools`.
    pub fn set_tools(
        &self,
        enabled_tools: Vec<EnabledToolSpec>,
        read_roots: Vec<PathBuf>,
    ) -> (u64, Vec<String>) {
        let (generation, names, dropped_asks) = {
            let mut guard = self.lock_tools();
            let kept_ids: HashSet<&str> = enabled_tools.iter().map(|t| t.id.as_str()).collect();
            guard.session_grants.retain(|id, _| kept_ids.contains(id.as_str()));
            let before_asks = guard.pending_asks.len();
            guard.pending_asks.retain(|_, pending| {
                pending.ask.kind != ToolAskKind::Run || kept_ids.contains(pending.ask.tool_id.as_str())
            });
            let dropped = guard.pending_asks.len() != before_asks;
            for tool in &enabled_tools {
                guard.denied_enables.remove(&tool.name);
            }
            guard.tools_gen = guard.tools_gen.saturating_add(1);
            let generation = guard.tools_gen;
            let names = enabled_tools.iter().map(|t| t.name.clone()).collect();
            guard.enabled_tools = enabled_tools;
            guard.read_roots = read_roots;
            (generation, names, dropped)
        };
        if dropped_asks {
            self.observer.on_asks_changed();
        }
        (generation, names)
    }

    /// Returns whether `tool_id` holds an active in-memory session grant.
    ///
    /// When the grant was initialized without an on-disk baseline (e.g. via [`Self::set_grant`]
    /// for `Grant::Session`, where Desktop persists `Grant::Ask`), latches the first observed
    /// on-disk grant so any subsequent external downgrade or file deletion revokes the session.
    pub(crate) fn session_active(&self, tool_id: &str, current_disk_grant: Option<Grant>) -> bool {
        let mut guard = self.lock_tools();
        let Some(slot) = guard.session_grants.get_mut(tool_id) else {
            return false;
        };
        let downgraded = match (*slot, current_disk_grant) {
            (Some(prev), Some(cur)) => cur < prev,
            (Some(_), None) => true,
            (None, Some(cur)) => {
                *slot = Some(cur);
                false
            }
            (None, None) => false,
        };
        if downgraded {
            guard.session_grants.remove(tool_id);
            return false;
        }
        true
    }

    pub(crate) fn grant_session(&self, tool_id: &str, disk_grant: Option<Grant>) {
        self.lock_tools()
            .session_grants
            .insert(tool_id.to_owned(), disk_grant);
    }

    pub(crate) fn clear_session_grant(&self, tool_id: &str) {
        self.lock_tools().session_grants.remove(tool_id);
    }

    pub(crate) fn clear_all_session_grants(&self) {
        self.lock_tools().session_grants.clear();
    }

    /// Updates in-memory session grants when the person changes a tool's grant in settings.
    pub fn set_grant(&self, tool_id: &str, grant: Grant) {
        let mut guard = self.lock_tools();
        match grant {
            Grant::Session => {
                guard.session_grants.insert(tool_id.to_owned(), None);
            }
            Grant::Ask | Grant::Always => {
                guard.session_grants.remove(tool_id);
            }
        }
    }

    pub(crate) fn is_enable_denied(&self, name: &str) -> bool {
        self.lock_tools().denied_enables.contains(name)
    }

    pub(crate) fn enable_denials_full(&self) -> bool {
        self.lock_tools().denied_enables.len() >= MAX_DENIED_ENABLES
    }

    pub(crate) fn mark_enable_denied(&self, name: &str) {
        let mut guard = self.lock_tools();
        if guard.denied_enables.len() < MAX_DENIED_ENABLES {
            guard.denied_enables.insert(name.to_owned());
        }
    }

    pub(crate) fn session_baseline(&self, project: &str) -> Option<TrustBaseline> {
        self.lock_tools().approved_baselines.get(project).cloned()
    }

    pub(crate) fn remember_baseline(&self, project: &str, baseline: TrustBaseline) {
        self.lock_tools()
            .approved_baselines
            .insert(project.to_owned(), baseline);
    }
}
