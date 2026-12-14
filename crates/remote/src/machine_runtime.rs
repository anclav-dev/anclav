//! The use cases' ports for machines on servers (see `machines`): what runs
//! through the forwarded control socket is the same client as here; what
//! needs the server is the helper; project sync runs on this computer over
//! the forwarded `sync.sock`.

use std::path::PathBuf;
use std::sync::PoisonError;
use std::time::Duration;

use anclav_app::{
    AdapterError, BaseImage, BootPlan, BrowserRequest, FontDisk, HarnessAccounts, IdlePolicy, JournalPage,
    MachineDisks, MachineProcesses, MachineReach, MachineRuntime, ProcessFeed, ProfileStore, ProjectPlan,
    RequestJournal, RuntimeStatus, SecretVault, ServerStore, ServerVault,
};
use anclav_domain::{
    AccountAnswer, AccountAsk, AddonAnswer, AddonAsk, CryptState, DataAnswer, DataAsk, DataRefusal, Endpoint,
    EnvVar, ExitAddress, FileAnswer, FileAsk, FileRefusal, FontSystem, GuestVersion, HarnessStageAnswer,
    HarnessStageAsk, Install, JournalEntry, MachineCommand, ModelId, ModelsAsk, PlainName, ProcessSignal,
    ProfileId, SecretVar, SignalRefusal, SyncReport, UnitState,
};
use anclav_vmm_client::{spec, status};
use anclav_vmm_protocol::{
    ControlRequest, ControlResponse, SPEC_FILE, SSH_SOCKET, VmSecrets, write_json_atomic,
};

use crate::machine_files;
use crate::machines::{RemoteMachines, Result, is_unreached};
use crate::sync::{LAST_SYNC, remove_if_exists, unsynced};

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
                let s = self.with_projects(id, s);
                self.remember(id, &s);
                Ok(s)
            }
            None => self.status(id),
        }
    }
    fn start(&self, id: &ProfileId, plan: &BootPlan) -> Result<()> {
        let (profile, server) = self.profile_and_server(id)?;
        Self::check_start_allowed(id, &profile, &server)?;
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
            let spec = spec::vm_spec(&there, Vec::new());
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
            // Prevent concurrent status polls from restarting sync loops during stop,
            // and finish the final sync cycle while `sync.sock` is still live.
            let _stopping = self.sync.stopping(id);
            self.sync.finish(id, LAST_SYNC);
            // Asked the orderly way first (the guest's power off).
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
        let dir = self.dir(id);
        let state_dir = self.state_dir(id);
        let server = self.server_of(id).ok();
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
        self.sync.set(id, &self.dir(id), &self.state_dir(id), specs);
        Ok(())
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
        self.machine(id).set_idle(idle)
    }
    fn set_exit_pin(&self, id: &ProfileId, pin: &anclav_domain::ExitPin) -> Result<bool> {
        self.machine(id).set_exit_pin(pin)
    }
    /// The providers' keys reach the guest's sessions from the VMM's memory,
    /// over the forwarded control socket: never the server's disk.
    fn set_session_secrets(&self, id: &ProfileId, secrets: &[SecretVar]) -> Result<bool> {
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
        self.machine(id).exit_address(again)
    }
    fn new_tor_circuit(&self, id: &ProfileId) -> Result<()> {
        self.machine(id).new_tor_circuit()
    }
}

impl<P: ProfileStore, S: ServerStore, K: ServerVault + SecretVault> MachineDisks for RemoteMachines<P, S, K> {
    /// The image's root goes up once (checked by sha256), the disk is made
    /// from it there.
    fn ensure(&self, id: &ProfileId, image: &BaseImage, size_mib: u32) -> Result<PathBuf> {
        let (profile, server) = self.profile_and_server(id)?;
        let report = self.helper(&server, id, &MachineCommand::Status, &[])?;
        self.ensure_unlocked(&profile, &server, &report)?;
        let made: Result<PathBuf> = (|| {
            machine_files::put(&self.remote, &self.sums, &server, &report.data, &image.rootfs)?;
            let disk = MachineCommand::Disk {
                image: image.id.clone(),
                size_mib,
            };
            let made = self.helper(&server, id, &disk, &[])?;
            made.disk
                .map(|d| PathBuf::from(d.as_str()))
                .ok_or_else(|| "the server made no disk".into())
        })();
        if made.is_err() && profile.encrypted {
            let _ = self.helper(&server, id, &MachineCommand::Lock, &[]);
        }
        made
    }
    fn root_fs_uuid(&self, id: &ProfileId) -> Result<Option<String>> {
        let (profile, server) = self.profile_and_server(id)?;
        let report = self.helper(&server, id, &MachineCommand::Status, &[])?;
        if !profile.encrypted || report.crypt != CryptState::Locked {
            return Ok(report.root_uuid);
        }
        // `anclav-lock@` locks the container when provisioning powers off;
        // unlock before reading so the next boot sees the provisioned disk UUID.
        self.ensure_unlocked(&profile, &server, &report)?;
        Ok(self.helper(&server, id, &MachineCommand::Status, &[])?.root_uuid)
    }
    fn used_bytes(&self, _: &ProfileId) -> Result<Option<u64>> {
        Ok(None)
    }
    fn delete(&self, id: &ProfileId) -> Result<()> {
        let (profile, server) = self.profile_and_server(id)?;
        if profile.encrypted {
            self.helper(&server, id, &MachineCommand::Lock, &[])?;
        }
        self.helper(&server, id, &MachineCommand::Forget, &[])?;
        Ok(())
    }
    /// The person's fonts are this computer's (`ByLocation` keeps them here).
    fn fonts(&self, _: FontSystem) -> Result<Option<FontDisk>> {
        Ok(None)
    }
    fn take_fonts(&self, _: FontSystem, _: &[PathBuf], _: &dyn Fn(&str) -> bool) -> Result<Option<FontDisk>> {
        Ok(None)
    }
}

impl<P: ProfileStore, S: ServerStore, K: ServerVault + SecretVault> HarnessAccounts
    for RemoteMachines<P, S, K>
{
    fn accounts(&self, id: &ProfileId, ask: AccountAsk) -> std::result::Result<AccountAnswer, AdapterError> {
        self.machine(id).accounts(ask)
    }
}

impl<P: ProfileStore, S: ServerStore, K: ServerVault + SecretVault> MachineProcesses
    for RemoteMachines<P, S, K>
{
    fn watch_processes(&self, id: &ProfileId) -> Result<Box<dyn ProcessFeed>> {
        self.machine(id).watch_processes()
    }
    fn signal_process(
        &self,
        id: &ProfileId,
        pid: u32,
        started: u64,
        signal: ProcessSignal,
    ) -> Result<std::result::Result<(), SignalRefusal>> {
        self.machine(id).signal_process(pid, started, signal)
    }
}

/// Live agents' request journal over the forwarded control socket (ADR 0025);
/// returns empty cleanly when the remote machine is stopped or no control
/// socket answers.
impl<P: ProfileStore, S: ServerStore, K: ServerVault + SecretVault> RequestJournal
    for RemoteMachines<P, S, K>
{
    fn rows(&self, id: &ProfileId, after: u64) -> Result<JournalPage> {
        let dir = self.dir(id);
        match anclav_vmm_client::control::journal(&dir, &ControlRequest::Journal { after })? {
            Some(ControlResponse::Journal { reading, rows }) => Ok(JournalPage {
                running: true,
                reading,
                rows,
            }),
            Some(_) => Err("the VMM answered something else to a journal request".into()),
            None => Ok(JournalPage::default()),
        }
    }

    fn entry(&self, id: &ProfileId, row: u64) -> Result<Option<JournalEntry>> {
        let dir = self.dir(id);
        match anclav_vmm_client::control::journal(&dir, &ControlRequest::JournalEntry { id: row })? {
            Some(ControlResponse::JournalEntry { entry }) => Ok(entry.map(|e| *e)),
            Some(_) => Err("the VMM answered something else to a journal request".into()),
            None => Ok(None),
        }
    }

    fn clear(&self, id: &ProfileId) -> Result<()> {
        let dir = self.dir(id);
        match anclav_vmm_client::control::journal(&dir, &ControlRequest::JournalClear)? {
            Some(ControlResponse::Journal { .. }) | None => Ok(()),
            Some(_) => Err("the VMM answered something else to a journal request".into()),
        }
    }
}
