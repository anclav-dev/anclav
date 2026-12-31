//! The use cases' ports for machines on servers (see `machines`): what runs
//! through the forwarded control socket is the same client as here; what
//! needs the server is the helper; project sync runs on this computer over
//! the forwarded `sync.sock`.

use std::path::PathBuf;
use std::sync::PoisonError;
use std::time::Duration;

use anclav_app::{
    BootPlan, BrowserRequest, EnabledToolPlan, IdlePolicy, MachineReach, MachineRuntime, ProfileStore,
    ProjectPlan, RuntimeStatus, SecretVault, ServerStore, ServerVault,
};
use anclav_domain::{
    AddonAnswer, AddonAsk, Answer, BrowserTabs, DataAnswer, DataAsk, DataRefusal, Endpoint, EnvVar,
    ExitAddress, FileAnswer, FileAsk, FileRefusal, Grant, GuestVersion, HarnessStageAnswer, HarnessStageAsk,
    HostBuildMode, IdleReason, Install, MachineCommand, ModelId, ModelsAsk, PlainName, Profile, ProfileId,
    SecretVar, SyncReport, ToolAsk, ToolRun, UnitState,
};
use anclav_vmm_client::{spec, status};
use anclav_vmm_protocol::{
    ControlRequest, HostBuildRelaySpec, SPEC_FILE, SSH_SOCKET, VmSecrets, write_json_atomic,
};

use crate::machine_files;
use crate::machines::{RemoteMachines, Result, is_unreached};
use crate::sync::{LAST_SYNC, remove_if_exists, unsynced};

impl<P: ProfileStore, S: ServerStore, K: ServerVault + SecretVault> RemoteMachines<P, S, K> {
    fn is_direct(&self, id: &ProfileId) -> Result<bool> {
        Ok(self
            .profiles
            .load(id)?
            .as_ref()
            .is_some_and(Profile::is_direct_host))
    }
}

impl<P: ProfileStore, S: ServerStore, K: ServerVault + SecretVault> MachineRuntime
    for RemoteMachines<P, S, K>
{
    fn guest_protocol(&self) -> u32 {
        self.protocol
    }
    /// A server's machine boots the server's copy of the image's kernel.
    fn booted_kernel(&self, _: &ProfileId) -> Result<Option<PathBuf>> {
        Ok(None)
    }
    fn status(&self, id: &ProfileId) -> Result<RuntimeStatus> {
        let server = self.server_of(id)?;
        if let Some(status) = self.fast_status(id) {
            return Ok(status);
        }
        match self.read(id, &server) {
            Err(e) if is_unreached(&e) => self.unreached(id, e),
            other => other,
        }
    }
    /// Returns the last cached status without blocking on SSH (refreshed by
    /// background tasks and `start`/`stop`/`status`).
    fn reported_status(&self, id: &ProfileId) -> Result<RuntimeStatus> {
        Ok(self.cached_status(id))
    }
    fn check_exit(&self, id: &ProfileId) -> Result<RuntimeStatus> {
        let current = self.status(id)?;
        let RuntimeStatus::Running { .. } = current else {
            return Ok(current);
        };
        let dir = self.dir(id);
        match anclav_vmm_client::control::request(&dir, &ControlRequest::CheckExit)? {
            Some(s) => {
                let mut s = status::running(s, &dir);
                if let RuntimeStatus::Running { reach, .. } = &mut s {
                    *reach = MachineReach::Connected;
                }
                let s = self.with_direct_ports(id, s);
                let s = self.with_projects(id, s);
                self.remember(id, &s);
                Ok(s)
            }
            None => self.status(id),
        }
    }
    fn can_start(&self, id: &ProfileId) -> Result<()> {
        self.check_part(&self.server_of(id)?)
    }
    fn start(&self, id: &ProfileId, plan: &BootPlan) -> Result<()> {
        let (profile, server) = self.profile_and_server(id)?;
        if profile.is_direct_host() {
            return self.start_direct(&profile, &server, plan);
        }
        Self::check_start_allowed(id, &profile, &server)?;
        self.check_part(&server)?;
        crate::exit_check::refuse_login_exit(&self.servers, &server, &plan.network.exit)?;
        crate::exit_check::refuse_routed_exit(&self.servers, &profile.exit, &plan.network.exit)?;
        let target_arch = Self::target_arch(&server, plan)?;
        let report = self.helper(&server, id, &MachineCommand::Status, &[])?;
        if report.state == UnitState::Running {
            return Err(format!("{id} is already running").into());
        }
        self.ensure_unlocked(&profile, &server, &report)?;
        let mut vm_started = false;
        let launched: Result<()> = (|| {
            let data = &report.data;
            let put = |p: &PathBuf| {
                machine_files::put(&self.remote, &self.sums, &server, data, p).map(PathBuf::from)
            };
            let mut there = plan.clone();
            there.kernel = put(&plan.kernel)?;
            there.initrd = put(&plan.initrd)?;
            there.system_layer = put(&plan.system_layer)?;
            there.browser_layer = plan.browser_layer.as_ref().map(put).transpose()?;
            // Fonts, browser override, host build, and projects stay on this computer (ADR 0019): sync runs
            // locally over forwarded `sync.sock`, so host paths and markers never reach the server.
            there.browser_fonts = None;
            there.browser_override = None;
            there.host_build = None;
            there.projects.clear();
            if !profile.persona_enabled {
                there.midr = None;
                there.id_caps = None;
            }
            let mut spec = spec::vm_spec_for_arch(&there, Vec::new(), target_arch);
            if let Some(ref hb) = plan.host_build {
                spec.host_build_relay = Some(HostBuildRelaySpec {
                    enabled_tools: hb.enabled_tools.iter().map(|t| t.name.clone()).collect(),
                });
            }
            let secrets = VmSecrets {
                exit: plan.network.exit.split().1,
                entry: plan.network.entry.secrets(),
                sessions: plan.guest.secrets.clone(),
            };
            let mut input = zeroize::Zeroizing::new(Vec::new());
            serde_json::to_writer(&mut *input, &spec)?;
            input.push(b'\n');
            serde_json::to_writer(&mut *input, &secrets)?;
            let started = self.helper(&server, id, &MachineCommand::Start, &input)?;
            drop(input);
            vm_started = true;
            self.forward(&server, id, &started.run)?;
            if let Some(ref hb) = plan.host_build {
                self.attach_bridge_on_start(&server, id, &started.run, hb)?;
            } else {
                self.stop_bridge(Some(&server), id);
            }
            // Its exit and identity, read by the status as for a machine here.
            write_json_atomic(&self.dir(id).join(SPEC_FILE), &spec)?;
            let mut starting = status::setting_up(&self.dir(id));
            if let RuntimeStatus::Running { reach, .. } = &mut starting {
                *reach = MachineReach::Connected;
            }
            self.remember(id, &starting);
            Ok(())
        })();
        if launched.is_err() {
            self.sync.stop_all(id);
            self.stop_bridge(Some(&server), id);
            if vm_started {
                let _ = self.helper(&server, id, &MachineCommand::Stop, &[]);
                self.remote.unforward_dir(Some(&server), &self.dir(id));
            }
            if profile.encrypted {
                let _ = self.helper(&server, id, &MachineCommand::Lock, &[]);
            }
        }
        launched
    }
    fn wait_settled(&self, id: &ProfileId, timeout: Duration) -> Result<RuntimeStatus> {
        match self.machine(id).wait_settled(timeout) {
            Ok(Some(s)) => {
                let mut s = status::running(s, &self.dir(id));
                if let RuntimeStatus::Running { reach, .. } = &mut s {
                    *reach = MachineReach::Connected;
                }
                if let Ok(Some(profile)) = self.profiles.load(id) {
                    self.reconcile_sync(&profile, &s);
                }
                let s = self.with_direct_ports(id, s);
                let s = self.with_projects(id, s);
                self.remember(id, &s);
                Ok(s)
            }
            _ => self.status(id),
        }
    }
    fn wait_stopped(&self, id: &ProfileId, timeout: Duration) -> Result<RuntimeStatus> {
        self.wait_for(id, timeout, |s| matches!(s, RuntimeStatus::Stopped { .. }))
    }
    fn stop(&self, id: &ProfileId, timeout: Duration) -> Result<()> {
        let (profile, server) = self.profile_and_server(id)?;
        let running = matches!(self.read(id, &server)?, RuntimeStatus::Running { .. });
        if running {
            let _stopping = self.sync.stopping(id);
            self.sync.finish(id, LAST_SYNC);
            self.stop_bridge(Some(&server), id);
            self.stop_vault_proxy(id);
            self.close_all_direct_ports(Some(&server), id);
            let _ = anclav_vmm_client::control::request(&self.dir(id), &ControlRequest::Stop);
            if let RuntimeStatus::Running { .. } = self.wait_stopped(id, timeout)? {
                self.helper(&server, id, &MachineCommand::Stop, &[])?;
                if let RuntimeStatus::Running { .. } = self.wait_stopped(id, timeout)? {
                    return Err(format!("{id} did not stop").into());
                }
            }
            self.remote.unforward_dir(Some(&server), &self.dir(id));
        } else {
            self.sync.stop_all(id);
            self.stop_bridge(Some(&server), id);
            self.stop_vault_proxy(id);
            self.close_all_direct_ports(Some(&server), id);
        }
        if profile.encrypted {
            self.helper(&server, id, &MachineCommand::Lock, &[])?;
        }
        Ok(())
    }
    fn ssh_socket(&self, id: &ProfileId) -> PathBuf {
        self.dir(id).join(SSH_SOCKET)
    }
    fn view_socket(&self, id: &ProfileId) -> PathBuf {
        self.dir(id).join(anclav_vmm_protocol::VIEW_SOCKET)
    }
    fn remove(&self, id: &ProfileId) -> Result<()> {
        let _stopping = self.sync.stopping(id);
        self.sync.stop_all(id);
        let server = self.server_of(id).ok();
        self.stop_bridge(server.as_ref(), id);
        self.stop_vault_proxy(id);
        let dir = self.dir(id);
        let state_dir = self.state_dir(id);
        self.close_all_direct_ports(server.as_ref(), id);
        self.remote.unforward_dir(server.as_ref(), &dir);
        self.known
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id);
        remove_if_exists(&dir)?;
        if state_dir != dir {
            remove_if_exists(&state_dir)?;
        }
        Ok(())
    }
    fn set_projects(&self, id: &ProfileId, projects: &[ProjectPlan]) -> Result<()> {
        let specs = spec::projects(projects);
        self.update_bridge_projects(id, &specs);
        self.sync.set(id, &self.dir(id), &self.state_dir(id), specs);
        Ok(())
    }
    fn set_host_build_mode(&self, id: &ProfileId, mode: HostBuildMode) -> Result<()> {
        self.bridge_set_mode(id, mode)
    }
    fn set_computer_tools(&self, id: &ProfileId, tools: &[EnabledToolPlan], roots: &[PathBuf]) -> Result<()> {
        self.bridge_set_computer_tools(id, tools, roots)
    }
    fn set_tool_grant(&self, id: &ProfileId, tool_id: &str, grant: Grant) -> Result<()> {
        self.bridge_set_tool_grant(id, tool_id, grant);
        Ok(())
    }
    fn tool_asks(&self, id: &ProfileId) -> Result<Vec<ToolAsk>> {
        Ok(self.bridge_tool_asks(id))
    }
    fn answer_tool_ask(&self, id: &ProfileId, ask_id: &str, answer: Answer) -> Result<()> {
        self.bridge_answer_tool_ask(id, ask_id, answer);
        Ok(())
    }
    fn drain_tool_runs(&self, id: &ProfileId) -> Result<Vec<ToolRun>> {
        Ok(self.bridge_drain_tool_runs(id))
    }
    fn accept_file(&self, id: &ProfileId, project: &str, path: &str, hash: &str) -> Result<()> {
        self.sync.accept(id, project, path, hash).map_err(Into::into)
    }
    fn guest_version(&self, id: &ProfileId, project: &str, path: &str) -> Result<GuestVersion> {
        self.sync.look(id, project, path).map_err(Into::into)
    }
    fn unsynced_projects(&self, id: &ProfileId) -> Result<Vec<String>> {
        let names = unsynced(&self.state_dir(id));
        let Ok(Some(profile)) = self.profiles.load(id) else {
            return Ok(names);
        };
        Ok(names
            .into_iter()
            .filter(|n| profile.projects.iter().any(|p| p.name.as_str() == n))
            .collect())
    }
    fn project_report(&self, id: &ProfileId, name: &str) -> Result<Option<SyncReport>> {
        Ok(self.sync.report(id, name))
    }
    fn browser(&self, id: &ProfileId, request: &BrowserRequest) -> Result<()> {
        self.machine(id).browser(request)
    }
    fn browser_data(
        &self,
        id: &ProfileId,
        ask: DataAsk,
    ) -> Result<std::result::Result<DataAnswer, DataRefusal>> {
        self.machine(id).browser_data(ask)
    }
    fn browser_addon(
        &self,
        id: &ProfileId,
        ask: AddonAsk,
    ) -> Result<std::result::Result<AddonAnswer, DataRefusal>> {
        self.machine(id).browser_addon(ask)
    }
    fn install(&self, id: &ProfileId, packages: &[Install], environment: &[EnvVar]) -> Result<u64> {
        self.machine(id).install(packages, environment)
    }
    fn harness_stage(&self, id: &ProfileId, ask: HarnessStageAsk) -> Result<HarnessStageAnswer> {
        self.machine(id).harness_stage(ask)
    }
    fn uninstall(&self, id: &ProfileId, packages: &[PlainName], environment: &[EnvVar]) -> Result<()> {
        self.machine(id).uninstall(packages, environment)
    }
    fn set_idle(&self, id: &ProfileId, idle: IdlePolicy) -> Result<bool> {
        let effective = if self.is_direct(id)? {
            IdlePolicy {
                give_back_after: None,
                stop_after: None,
                keep_awake: false,
                browser_sleep_after: idle.browser_sleep_after,
            }
        } else {
            idle
        };
        self.machine(id).set_idle(effective)
    }
    fn touch_activity(&self, id: &ProfileId, reason: IdleReason) -> Result<()> {
        if self.is_direct(id)? {
            return Ok(());
        }
        self.machine(id).touch_activity(reason)
    }
    fn snooze_idle(&self, id: &ProfileId, duration: Duration) -> Result<bool> {
        if self.is_direct(id)? {
            return Ok(false);
        }
        self.machine(id).snooze_idle(duration)
    }
    fn browser_viewer(&self, id: &ProfileId, active: bool) -> Result<()> {
        self.machine(id).browser_viewer(active)
    }
    fn set_exit_pin(&self, id: &ProfileId, pin: &anclav_domain::ExitPin) -> Result<bool> {
        self.machine(id).set_exit_pin(pin)
    }
    fn port_open(&self, id: &ProfileId, guest_port: u16) -> Result<u16> {
        let (profile, server) = self.profile_and_server(id)?;
        if profile.is_direct_host() {
            return self.direct_port_open(&server, id, guest_port);
        }
        Err("port forwarding is not supported for this machine".into())
    }
    fn port_close(&self, id: &ProfileId, guest_port: u16) -> Result<()> {
        let (profile, server) = self.profile_and_server(id)?;
        if profile.is_direct_host() {
            self.direct_port_close(&server, id, guest_port);
        }
        Ok(())
    }
    fn set_pinned_ports(&self, id: &ProfileId, ports: &[u16]) -> Result<bool> {
        let req = ControlRequest::PinnedPorts {
            ports: ports.to_vec(),
        };
        Ok(anclav_vmm_client::control::request(&self.dir(id), &req)?.is_some())
    }
    fn set_session_secrets(&self, id: &ProfileId, secrets: &[SecretVar]) -> Result<bool> {
        if self.update_direct_secrets(id, secrets) == Some(true) || self.is_direct(id)? {
            let vars = crate::direct_vault::direct_session_vars(secrets, None);
            return self.machine(id).set_session_secrets(&vars);
        }
        self.machine(id).set_session_secrets(secrets)
    }
    fn set_endpoints(&self, id: &ProfileId, endpoints: &[Endpoint]) -> Result<bool> {
        self.machine(id).set_endpoints(endpoints)
    }
    fn list_models(&self, id: &ProfileId, ask: &ModelsAsk) -> Result<Vec<ModelId>> {
        self.machine(id).list_models(ask)
    }
    fn files(&self, id: &ProfileId, ask: FileAsk) -> Result<std::result::Result<FileAnswer, FileRefusal>> {
        self.machine(id).files(ask)
    }
    fn exit_address(&self, id: &ProfileId, again: bool) -> Result<Option<ExitAddress>> {
        if let Ok((profile, server)) = self.profile_and_server(id)
            && profile.is_direct_host()
        {
            return Ok(crate::machine_direct::direct_exit_address(&server));
        }
        self.machine(id).exit_address(again)
    }
    fn new_tor_circuit(&self, id: &ProfileId) -> Result<()> {
        self.machine(id).new_tor_circuit()
    }
    fn browser_tabs(&self, id: &ProfileId) -> Result<BrowserTabs> {
        self.machine(id).browser_tabs()
    }
}
