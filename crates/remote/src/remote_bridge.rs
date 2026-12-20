//! Host-side Computer Tools bridge runner for server profiles (ADR 0038).
//!
//! Runs `anclav-host-bridge` locally on this computer for both KVM `ServerVm`
//! (relayed from guest `vsock:7003`) and `DirectHost` VPS profiles, exposing it
//! to the server over a rotated SSH `-R host-build` reverse Unix socket.
//! Host paths, host usernames, `permissions.json`, and `host-build-trust.json`
//! stay strictly on this computer; only plain tool names ever cross SSH.

#[path = "remote_bridge_lease.rs"]
mod lease;

use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use anclav_app::{
    EnabledToolPlan, HostBuildPlan, ProfileStore, SecretVault, ServerStore, ServerVault, VmmTooOld,
};
use anclav_domain::{
    Answer, Grant, HostBuildMode, MachineCommand, Profile, ProfileId, RemoteFolder, Server, ToolAsk, ToolRun,
};
use anclav_host_bridge::{Bridge, BridgeObserver, Live, SyncFlush, make_runner};
use anclav_vmm_client::spec;
use anclav_vmm_protocol::ProjectSpec;

use crate::machines::{RemoteMachines, Result, private_dir};
use crate::reverse::HOST_BUILD_NAME;

pub(crate) use lease::RemoteBridges;
use lease::{
    BRIDGE_INSTANCE, BridgeLease, Counters, ForwardObserver, ServedBridge, next_bridge_socket,
    spawn_stoppable_listener,
};

/// Callback that computes a [`HostBuildPlan`] on demand (for re-attaching a running server profile).
pub type HostBuildPlanner = Arc<dyn Fn(&ProfileId) -> Option<HostBuildPlan> + Send + Sync>;

impl<P, S, K> RemoteMachines<P, S, K> {
    /// Registers an observer notified immediately when any server bridge's asks or runs change.
    pub fn set_tools_observer(&self, observer: Arc<dyn BridgeObserver>) {
        *self
            .bridges
            .observer
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(observer);
    }

    /// Registers a plan builder used to re-attach host-side bridges after an app restart.
    pub fn set_host_build_planner(&self, planner: HostBuildPlanner) {
        *self
            .bridges
            .planner
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(planner);
    }

    /// Whether this process currently serves an active host-side bridge for `id`.
    pub fn has_active_bridge(&self, id: &ProfileId) -> bool {
        self.bridges
            .served
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains_key(id)
    }

    /// Profiles with an active host-side bridge in this process.
    pub fn active_bridge_profiles(&self) -> Vec<ProfileId> {
        self.bridges
            .served
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .keys()
            .cloned()
            .collect()
    }

    /// Returns `(instance_id, asks_seq, runs_seq)` for `id`'s active host-side bridge, if any.
    pub fn bridge_snapshot(&self, id: &ProfileId) -> Option<(u32, u32, u32)> {
        let map = self.bridges.served.lock().unwrap_or_else(PoisonError::into_inner);
        let b = map.get(id)?;
        Some((
            b.instance_id,
            b.counters.asks.load(Ordering::Acquire),
            b.counters.runs.load(Ordering::Acquire),
        ))
    }

    /// Stops every host-side bridge served by this process (called on app exit).
    pub fn stop_all_bridges(&self) {
        let all: Vec<_> = self
            .bridges
            .served
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .drain()
            .collect();
        for (id, served) in all {
            let stale = self.current_bridge_run(&id).ok().flatten().as_deref() != Some(served.run.as_str());
            self.unforward_bridge_reverse(&served.server, &served.remote_run, stale);
            served.stop();
        }
    }

    fn bridge_attach_gate(&self, id: &ProfileId) -> Arc<Mutex<()>> {
        self.bridges
            .attach_gates
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(id.clone())
            .or_default()
            .clone()
    }

    fn plan_host_build(&self, id: &ProfileId) -> Option<HostBuildPlan> {
        let planner = self
            .bridges
            .planner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()?;
        planner(id)
    }

    fn live_of(&self, id: &ProfileId) -> Option<Arc<Live>> {
        self.bridges
            .served
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .map(|b| Arc::clone(&b.live))
    }

    pub(crate) fn update_bridge_projects(&self, id: &ProfileId, specs: &[ProjectSpec]) {
        if let Some(live) = self.live_of(id) {
            live.replace_projects(specs);
        }
    }

    fn unforward_bridge_reverse(&self, server: &Server, remote_run: &str, stale: bool) {
        if stale {
            self.remote
                .forget_stale_reverse_named(server, remote_run, HOST_BUILD_NAME);
        } else {
            self.remote
                .unforward_reverse_named(server, remote_run, HOST_BUILD_NAME);
        }
    }

    pub(crate) fn stop_bridge(&self, server: Option<&Server>, id: &ProfileId) {
        self.teardown_bridge(server, id, false);
    }

    fn teardown_bridge(&self, server: Option<&Server>, id: &ProfileId, stale: bool) {
        let old = self
            .bridges
            .served
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id);
        if let Some(served) = old {
            let srv = server.unwrap_or(&served.server);
            self.unforward_bridge_reverse(srv, &served.remote_run, stale);
            served.stop();
        }
    }

    fn bind_and_forward_bridge(
        &self,
        server: &Server,
        id: &ProfileId,
        remote_run: &str,
        plan: &HostBuildPlan,
        lease: BridgeLease,
    ) -> Result<()> {
        let dir = self.dir(id);
        private_dir(&dir)?;
        let state_dir = self.state_dir(id);
        private_dir(&state_dir)?;
        let local_sock = next_bridge_socket(&dir);
        let hb_spec = spec::host_build_spec(plan);
        let counters = Arc::new(Counters {
            asks: AtomicU32::new(0),
            runs: AtomicU32::new(0),
        });
        let observer: Arc<dyn BridgeObserver> = Arc::new(ForwardObserver {
            bridges: Arc::clone(&self.bridges),
            counters: Arc::clone(&counters),
        });
        let live = Arc::new(Live::with_observer(&hb_spec, observer));
        let runner = make_runner(&hb_spec);
        let sync = Arc::clone(&self.sync);
        let pid = id.clone();
        let flusher: SyncFlush = Arc::new(move |project, timeout| sync.flush(&pid, project, timeout));
        let bridge = Arc::new(
            Bridge::new(hb_spec, (*live).clone(), runner)
                .flushing_with(flusher)
                .recording_in(&state_dir),
        );
        let stop = Arc::new(AtomicBool::new(false));
        spawn_stoppable_listener(&local_sock, bridge, Arc::clone(&stop))?;
        if let Err(err) = self
            .remote
            .forward_reverse_named(server, &local_sock, remote_run, HOST_BUILD_NAME)
        {
            live.stop();
            stop.store(true, Ordering::Release);
            let _ = UnixStream::connect(&local_sock);
            let _ = std::fs::remove_file(&local_sock);
            return Err(err);
        }
        let entry = ServedBridge {
            live,
            local_sock,
            remote_run: remote_run.to_owned(),
            server: server.clone(),
            mode: plan.mode,
            instance_id: BRIDGE_INSTANCE.fetch_add(1, Ordering::Relaxed),
            counters,
            stop,
            run: lease.run,
            _lease: lease.held,
        };
        let old = self
            .bridges
            .served
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id.clone(), entry);
        if let Some(old) = old {
            old.stop();
        }
        Ok(())
    }

    pub(crate) fn attach_bridge_on_start(
        &self,
        server: &Server,
        id: &ProfileId,
        remote_run: &RemoteFolder,
        plan: &HostBuildPlan,
    ) -> Result<()> {
        let gate = self.bridge_attach_gate(id);
        let _attaching = gate.lock().unwrap_or_else(PoisonError::into_inner);
        self.stop_bridge(Some(server), id);
        if !self.serves_vault {
            let _ = self.bridge_run(id, true);
            return Ok(());
        }
        let lease = self.new_bridge_lease(id)?;
        self.bind_and_forward_bridge(server, id, remote_run.as_str(), plan, lease)
    }

    pub(crate) fn ensure_bridge_attached(
        &self,
        server: &Server,
        id: &ProfileId,
        remote_run: &RemoteFolder,
        profile: Option<&Profile>,
    ) -> Result<()> {
        let gate = self.bridge_attach_gate(id);
        let _attaching = gate.lock().unwrap_or_else(PoisonError::into_inner);
        if self.serves_old_bridge_run(id) {
            self.teardown_bridge(Some(server), id, true);
        }
        let existing_sock = self
            .bridges
            .served
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .map(|b| b.local_sock.clone());
        if let Some(local_sock) = existing_sock {
            return self.remote.forward_reverse_named(
                server,
                &local_sock,
                remote_run.as_str(),
                HOST_BUILD_NAME,
            );
        }
        if !self.serves_vault || !profile.is_some_and(|p| p.host_build_mode.is_enabled()) {
            return Ok(());
        }
        let Some(plan) = self.plan_host_build(id) else {
            return Ok(());
        };
        let current = self.bridge_run(id, false)?;
        let Some(lease) = self.bridge_lease(id, &current)? else {
            return Ok(());
        };
        self.bind_and_forward_bridge(server, id, remote_run.as_str(), &plan, lease)
    }
}

impl<P: ProfileStore, S: ServerStore, K: ServerVault + SecretVault> RemoteMachines<P, S, K> {
    fn push_remote_tool_names(&self, id: &ProfileId, tools: &[EnabledToolPlan]) -> Result<()> {
        let sanitized: Vec<EnabledToolPlan> = tools
            .iter()
            .map(|t| EnabledToolPlan {
                id: t.id.clone(),
                name: t.name.clone(),
                program_path: PathBuf::new(),
            })
            .collect();
        self.machine(id).set_computer_tools(&sanitized, &[])
    }

    pub(crate) fn bridge_set_mode(&self, id: &ProfileId, mode: HostBuildMode) -> Result<()> {
        let (profile, server) = self.profile_and_server(id)?;
        if profile.is_direct_host() {
            if mode.is_off() {
                self.stop_bridge(Some(&server), id);
                return self.push_remote_tool_names(id, &[]);
            }
            let same_mode = self
                .bridges
                .served
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(id)
                .is_some_and(|b| b.mode == mode);
            if same_mode {
                return Ok(());
            }
            if !self.serves_vault {
                return Ok(());
            }
            let Some(mut plan) = self.plan_host_build(id) else {
                return Ok(());
            };
            plan.mode = mode;
            let report = self.helper(&server, id, &MachineCommand::Status, &[])?;
            let gate = self.bridge_attach_gate(id);
            let _attaching = gate.lock().unwrap_or_else(PoisonError::into_inner);
            self.stop_bridge(Some(&server), id);
            let lease = self.new_bridge_lease(id)?;
            self.bind_and_forward_bridge(&server, id, report.run.as_str(), &plan, lease)?;
            return self.push_remote_tool_names(id, &plan.enabled_tools);
        }
        if let Some(live) = self.live_of(id) {
            live.set_mode(mode);
            return Ok(());
        }
        if mode.is_off() {
            return Ok(());
        }
        Err(Box::new(VmmTooOld(id.clone())))
    }

    pub(crate) fn bridge_set_computer_tools(
        &self,
        id: &ProfileId,
        tools: &[EnabledToolPlan],
        read_roots: &[PathBuf],
    ) -> Result<()> {
        if let Some(live) = self.live_of(id) {
            live.set_tools(spec::enabled_tools(tools), read_roots.to_vec());
        }
        self.push_remote_tool_names(id, tools)
    }

    pub(crate) fn bridge_set_tool_grant(&self, id: &ProfileId, tool_id: &str, grant: Grant) {
        if let Some(live) = self.live_of(id) {
            live.set_grant(tool_id, grant);
        }
    }

    pub(crate) fn bridge_tool_asks(&self, id: &ProfileId) -> Vec<ToolAsk> {
        self.live_of(id).map(|l| l.open_asks()).unwrap_or_default()
    }

    pub(crate) fn bridge_answer_tool_ask(&self, id: &ProfileId, ask_id: &str, answer: Answer) {
        if let Some(live) = self.live_of(id) {
            let _ = live.answer_ask(ask_id, answer);
        }
    }

    pub(crate) fn bridge_drain_tool_runs(&self, id: &ProfileId) -> Vec<ToolRun> {
        self.live_of(id).map(|l| l.drain_runs()).unwrap_or_default()
    }
}

#[cfg(test)]
#[path = "remote_bridge_tests.rs"]
mod tests;
