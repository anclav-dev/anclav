//! [`MachineRuntime`] implementation for [`FakeRuntime`].

use std::path::PathBuf;
use std::time::Duration;

use anclav_domain::{
    Endpoint, EnvVar, GuestVersion, HarnessStageAnswer, HarnessStageAsk, Install, ModelId, ModelsAsk,
    PlainName, ProfileId, SecretVar,
};

use crate::boot::{BootMode, BootPlan};
use crate::ports::{MachinePhase, MachineRuntime, PortResult, RuntimeStatus};

use super::{FAKE_PROTOCOL, FakeRuntime, guest};

impl MachineRuntime for FakeRuntime {
    fn guest_protocol(&self) -> u32 {
        FAKE_PROTOCOL
    }
    fn set_host_build_mode(&self, id: &ProfileId, mode: anclav_domain::HostBuildMode) -> PortResult<()> {
        if *self.host_build_mode_unknown.borrow() {
            return Err(Box::new(crate::VmmTooOld(id.clone())));
        }
        self.calls
            .borrow_mut()
            .push(format!("host build mode {}", mode.as_str()));
        Ok(())
    }
    fn status(&self, _: &ProfileId) -> PortResult<RuntimeStatus> {
        if let Some(why) = self.status_fails.borrow().clone() {
            return Err(why.into());
        }
        let running = *self.running.borrow();
        if let Some(phase) = running {
            return Ok(RuntimeStatus::Running {
                phase,
                applied_revision: None,
                error: self.error.borrow().clone(),
                exit: self.plans.borrow().last().map(|p| p.network.exit.public()),
                identity: self.plans.borrow().last().map(|p| anclav_domain::Identity {
                    hostname: p.guest.hostname.clone(),
                    user: p.guest.user.clone(),
                    machine_id: p.guest.machine_id.clone(),
                }),
                network: self
                    .exit_down
                    .borrow()
                    .clone()
                    .map(|why| crate::ports::ExitState {
                        text: format!("exit down: {why}"),
                        down: Some(why),
                        hop: None,
                        pin_mismatch: None,
                    }),
                projects: self
                    .projects
                    .borrow()
                    .iter()
                    .map(|p| crate::ports::ProjectSync {
                        name: p.project.name.to_string(),
                        state: "synced".into(),
                        report: None,
                    })
                    .collect(),
                browser: self.browser_status.borrow().clone(),
                install: None,
                outdated: *self.outdated.borrow(),
                memory_given_back: *self.given_back.borrow(),
                reach: crate::MachineReach::Local,
                ports: self.ports.borrow().clone(),
                idle: *self.idle_status.borrow(),
                tool_asks_seq: 0,
                tool_runs_seq: 0,
            });
        }
        let last = *self.last.borrow();
        Ok(RuntimeStatus::Stopped {
            last: last.map(|l| l.0),
            applied_revision: last.and_then(|l| l.1),
            error: None,
            idle: false,
        })
    }
    fn can_start(&self, _: &ProfileId) -> PortResult<()> {
        match self.cannot_start.borrow().clone() {
            Some(why) => Err(why.into()),
            None => Ok(()),
        }
    }
    fn start(&self, _: &ProfileId, plan: &BootPlan) -> PortResult<()> {
        if let Some(why) = self.start_fails.borrow().clone() {
            *self.running.borrow_mut() = Some(MachinePhase::Ready);
            return Err(why.into());
        }
        self.plans.borrow_mut().push(plan.clone());
        match plan.mode {
            BootMode::Provision => {
                if !*self.break_provisioning.borrow() {
                    *self.disk_uuid.borrow_mut() = Some(plan.guest.fs_uuid.as_str().to_owned());
                }
                if *self.cut_provisioning_short.borrow() {
                    *self.last.borrow_mut() = Some((MachinePhase::Booting, None));
                    return Ok(());
                }
                if *self.break_provisioning.borrow() {
                    *self.running.borrow_mut() = Some(MachinePhase::Failed);
                    *self.error.borrow_mut() = Some(anclav_domain::Failure::new(
                        anclav_domain::Fault::AgentFailed,
                        "locale: unknown locale xx_XX",
                    ));
                    return Ok(());
                }
                *self.last.borrow_mut() = Some((MachinePhase::Applied, Some(plan.guest.revision)));
            }
            BootMode::Run => {
                *self.running.borrow_mut() = Some(MachinePhase::Ready);
                *self.projects.borrow_mut() = plan.projects.clone();
            }
        }
        Ok(())
    }
    fn booted_kernel(&self, _: &ProfileId) -> PortResult<Option<PathBuf>> {
        let running = self.running.borrow().is_some();
        Ok(self
            .plans
            .borrow()
            .last()
            .filter(|_| running)
            .map(|p| p.kernel.clone()))
    }
    fn set_idle(&self, id: &ProfileId, idle: crate::boot::IdlePolicy) -> PortResult<bool> {
        if self.fail_idle_for.borrow().as_ref() == Some(id) {
            return Err(format!("{id}: unreachable").into());
        }
        self.idle_policies.borrow_mut().push(idle);
        self.idle_policies_by_id.borrow_mut().push((id.clone(), idle));
        self.calls
            .borrow_mut()
            .push(format!("idle {:?}", idle.stop_after));
        Ok(self.running.borrow().is_some())
    }
    fn touch_activity(&self, _: &ProfileId, reason: anclav_domain::IdleReason) -> PortResult<()> {
        self.idle_touches.borrow_mut().push(reason);
        Ok(())
    }
    fn snooze_idle(&self, _: &ProfileId, duration: Duration) -> PortResult<bool> {
        self.idle_snoozes.borrow_mut().push(duration);
        Ok(self.running.borrow().is_some())
    }
    fn browser_viewer(&self, id: &ProfileId, active: bool) -> PortResult<()> {
        self.browser_viewers.borrow_mut().push((id.clone(), active));
        Ok(())
    }
    fn check_exit(&self, id: &ProfileId) -> PortResult<RuntimeStatus> {
        self.calls.borrow_mut().push("check exit".into());
        *self.exit_down.borrow_mut() = self.exit_checked.borrow().clone();
        self.status(id)
    }
    fn wait_settled(&self, id: &ProfileId, _: Duration) -> PortResult<RuntimeStatus> {
        let last = self.plans.borrow().last().map(|p| p.mode);
        if last == Some(BootMode::Provision) {
            self.while_provisioning.run();
        }
        if let Some(phase) = self.settles_to.borrow_mut().take() {
            *self.running.borrow_mut() = Some(phase);
        }
        self.status(id)
    }
    fn wait_stopped(&self, id: &ProfileId, _: Duration) -> PortResult<RuntimeStatus> {
        self.status(id)
    }
    fn stop(&self, _: &ProfileId, _: Duration) -> PortResult<()> {
        *self.stops.borrow_mut() += 1;
        *self.running.borrow_mut() = None;
        *self.error.borrow_mut() = None;
        Ok(())
    }
    fn ssh_socket(&self, id: &ProfileId) -> PathBuf {
        PathBuf::from(format!("/run/{id}/ssh.sock"))
    }
    fn set_projects(&self, _: &ProfileId, projects: &[crate::boot::ProjectPlan]) -> PortResult<()> {
        *self.projects.borrow_mut() = projects.to_vec();
        Ok(())
    }
    fn guest_version(&self, _: &ProfileId, _: &str, _: &str) -> PortResult<GuestVersion> {
        Err("no machine".into())
    }

    fn install(&self, id: &ProfileId, packages: &[Install], environment: &[EnvVar]) -> PortResult<u64> {
        self.running(id)?;
        if let Some(why) = self.install_fails.borrow().clone() {
            return Err(why.into());
        }
        let ids = packages
            .iter()
            .map(|p| format!("{}@{}", p.id.as_str(), p.version.as_str()));
        self.calls
            .borrow_mut()
            .push(format!("install {}", ids.collect::<Vec<_>>().join(" ")));
        *self.launchers.borrow_mut() = packages
            .iter()
            .filter_map(|p| p.launcher("/opt/harness/cmd"))
            .collect();
        *self.environment.borrow_mut() = environment.to_vec();
        Ok(1000)
    }

    fn harness_stage(&self, id: &ProfileId, ask: HarnessStageAsk) -> PortResult<HarnessStageAnswer> {
        self.running(id)?;
        if let Some(why) = self.install_fails.borrow().clone() {
            return Err(why.into());
        }
        match ask {
            HarnessStageAsk::Begin { package, version, .. } => {
                self.calls.borrow_mut().push(format!(
                    "stage-begin {}@{}",
                    package.as_str(),
                    version.as_str()
                ));
                Ok(HarnessStageAnswer::Transfer { transfer: 1 })
            }
            HarnessStageAsk::Chunk { bytes, .. } => {
                self.calls
                    .borrow_mut()
                    .push(format!("stage-chunk {}", bytes.0.len()));
                Ok(HarnessStageAnswer::Ack)
            }
            HarnessStageAsk::Install {
                install, environment, ..
            } => {
                self.calls.borrow_mut().push(format!(
                    "stage-install {}@{}",
                    install.id.as_str(),
                    install.version.as_str()
                ));
                *self.launchers.borrow_mut() = install.launcher("/opt/harness/cmd").into_iter().collect();
                *self.environment.borrow_mut() = environment;
                Ok(2000).map(|bytes| HarnessStageAnswer::Installed { bytes })
            }
            HarnessStageAsk::Cancel { transfer } => {
                self.calls.borrow_mut().push(format!("stage-cancel {transfer}"));
                Ok(HarnessStageAnswer::Ack)
            }
        }
    }

    fn uninstall(&self, id: &ProfileId, packages: &[PlainName], environment: &[EnvVar]) -> PortResult<()> {
        self.running(id)?;
        let ids = packages.iter().map(PlainName::as_str);
        self.calls
            .borrow_mut()
            .push(format!("uninstall {}", ids.collect::<Vec<_>>().join(" ")));
        *self.environment.borrow_mut() = environment.to_vec();
        Ok(())
    }

    fn set_session_secrets(&self, id: &ProfileId, secrets: &[SecretVar]) -> PortResult<bool> {
        let running = self.running(id).is_ok();
        if running {
            *self.secrets.borrow_mut() = secrets.to_vec();
        }
        Ok(running)
    }

    fn set_endpoints(&self, id: &ProfileId, endpoints: &[Endpoint]) -> PortResult<bool> {
        let running = self.running(id).is_ok();
        if running {
            *self.endpoints.borrow_mut() = endpoints.to_vec();
        }
        Ok(running)
    }

    fn list_models(&self, id: &ProfileId, ask: &ModelsAsk) -> PortResult<Vec<ModelId>> {
        self.running(id)?;
        let key = ask.key.as_ref().map_or("none", |k| k.expose());
        self.calls
            .borrow_mut()
            .push(format!("models {} key {key}", ask.endpoint.url.as_str()));
        Ok(self.models.borrow().clone())
    }

    fn accept_file(&self, _: &ProfileId, _: &str, _: &str, _: &str) -> PortResult<()> {
        Ok(())
    }
    fn unsynced_projects(&self, _: &ProfileId) -> PortResult<Vec<String>> {
        if *self.sync_sealed.borrow() {
            return Err(Box::new(crate::error::SyncStateSealed));
        }
        Ok(self.unsynced.borrow().clone())
    }
    fn exit_address(&self, _: &ProfileId, _: bool) -> PortResult<Option<anclav_domain::ExitAddress>> {
        Ok(self.exit_addr.borrow().clone())
    }
    fn new_tor_circuit(&self, id: &ProfileId) -> PortResult<()> {
        self.running(id)?;
        self.calls.borrow_mut().push("new_tor_circuit".into());
        Ok(())
    }

    fn browser_tabs(&self, id: &ProfileId) -> PortResult<anclav_domain::BrowserTabs> {
        self.running(id)?;
        self.calls.borrow_mut().push("tabs".into());
        Ok(self.tabs.borrow().clone())
    }
    fn browser(&self, _: &ProfileId, request: &crate::browser::BrowserRequest) -> PortResult<()> {
        if matches!(request, crate::browser::BrowserRequest::Close) && !*self.ignore_browser_close.borrow() {
            *self.browser_status.borrow_mut() =
                Some(crate::browser::BrowserStatus::Stopped { closed_unused: None });
        }
        *self.browser.borrow_mut() = Some(request.clone());
        Ok(())
    }

    fn browser_data(
        &self,
        id: &ProfileId,
        ask: anclav_domain::DataAsk,
    ) -> PortResult<Result<anclav_domain::DataAnswer, anclav_domain::DataRefusal>> {
        self.running(id)?;
        Ok(guest::browser_data(self, ask))
    }

    fn browser_addon(
        &self,
        id: &ProfileId,
        ask: anclav_domain::AddonAsk,
    ) -> PortResult<Result<anclav_domain::AddonAnswer, anclav_domain::DataRefusal>> {
        self.running(id)?;
        Ok(guest::browser_addon(self, ask))
    }

    fn files(
        &self,
        id: &ProfileId,
        ask: anclav_domain::FileAsk,
    ) -> PortResult<Result<anclav_domain::FileAnswer, anclav_domain::FileRefusal>> {
        self.running(id)?;
        Ok(self.files.borrow_mut().ask(ask))
    }

    fn view_socket(&self, id: &ProfileId) -> PathBuf {
        PathBuf::from(format!("/tmp/fake-{id}.view"))
    }

    fn port_open(&self, _: &ProfileId, guest_port: u16) -> PortResult<u16> {
        let mut ports = self.ports.borrow_mut();
        if let Some(p) = ports.iter_mut().find(|p| p.guest_port == guest_port) {
            let hp = p.host_port.unwrap_or(guest_port);
            p.host_port = Some(hp);
            return Ok(hp);
        }
        Err(format!("port {guest_port} is not listening in the machine").into())
    }

    fn port_close(&self, _: &ProfileId, guest_port: u16) -> PortResult<()> {
        let mut ports = self.ports.borrow_mut();
        if let Some(p) = ports.iter_mut().find(|p| p.guest_port == guest_port) {
            p.host_port = None;
        }
        Ok(())
    }

    fn set_pinned_ports(&self, _: &ProfileId, ports: &[u16]) -> PortResult<bool> {
        *self.pinned_ports.borrow_mut() = ports.to_vec();
        Ok(self.running.borrow().is_some())
    }

    fn remove(&self, _: &ProfileId) -> PortResult<()> {
        *self.last.borrow_mut() = None;
        Ok(())
    }
    fn copy_records(&self, id: &ProfileId, into: &std::path::Path) -> PortResult<()> {
        self.calls
            .borrow_mut()
            .push(format!("copy records of {id} into {}", into.display()));
        Ok(())
    }
    fn remove_unencrypted_records(&self, id: &ProfileId) -> PortResult<()> {
        self.calls
            .borrow_mut()
            .push(format!("remove unencrypted records of {id}"));
        Ok(())
    }
}
