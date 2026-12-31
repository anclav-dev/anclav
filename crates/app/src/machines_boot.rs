//! Provisioning and boot execution for [`MachineService`].

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anclav_domain::{EntryRoute, HostBuildMode, Profile, ProfileId};

use crate::boot::{BootMode, BootPlan, IdlePolicy};
use crate::browser_install::forget_data_now;
use crate::browser_update::active_browser_override;
use crate::entry::{EntryTunnel, check_entry_ready, resolve_boot_entry};
use crate::error::{AppError, StepExt};
use crate::ports::{
    BaseImage, ImageCatalog, MachineDisks, MachinePhase, MachineRuntime, MachineState, ProfileStore,
    ProxyStore, ProxyVault, RECORDS_IN_CONTAINER, RuntimeStatus, SecretVault, SshKeys,
};
use crate::profiles::local_disk_key;
use crate::since_boot::fonts_for;
use crate::stored::{Locked, kept, resolve_exit, resolve_exit_with};

use super::{
    BOOT_TIMEOUT, MachineService, STOP_TIMEOUT, StartOutcome, attach_host_build, bootable_image, ended_as,
    failed,
};

#[path = "machines_provision.rs"]
mod provision;
#[path = "machines_boot_userdata.rs"]
mod userdata;

#[cfg(test)]
#[path = "machines_boot_tests.rs"]
mod tests;

/// Hook invoked under `machine_lock` right after the VM reaches `Ready` (SSH reachable)
/// and strictly before `forget_browser_data`, `reconcile_on_boot`, and returning `Started`.
pub(super) type PostSshHook<'a> = dyn Fn(&ProfileId) -> Result<(), AppError> + 'a;

impl<S, I, D, K, R, V, P> MachineService<'_, S, I, D, K, R, V, P>
where
    S: ProfileStore,
    I: ImageCatalog,
    D: MachineDisks,
    K: SshKeys,
    R: MachineRuntime,
    V: SecretVault + ProxyVault,
    P: ProxyStore,
{
    /// Starts the machine: one start or restart of it at a time (its machine
    /// lock); one that finds a boot in flight waits for it instead of failing.
    pub fn start_with_log(
        &self,
        id: &ProfileId,
        default_entry: &EntryRoute,
        tunnel: &dyn EntryTunnel,
        host_build: Option<&super::HostBuildPlanProvider>,
        log: super::LogPolicy,
    ) -> Result<StartOutcome, AppError> {
        let _machine = self
            .store
            .machine_lock(id)
            .step("wait for the machine's other start")?;
        self.start_holding_machine(id, default_entry, tunnel, host_build, log)
    }

    /// The start, with the machine's lock held by the caller. A failed start
    /// stops the machine (locking what it unlocked) unless another start
    /// brought one up meanwhile: that one is never stopped.
    pub(super) fn start_holding_machine(
        &self,
        id: &ProfileId,
        default_entry: &EntryRoute,
        tunnel: &dyn EntryTunnel,
        host_build: Option<&super::HostBuildPlanProvider>,
        log: super::LogPolicy,
    ) -> Result<StartOutcome, AppError> {
        self.start_holding_machine_with(id, default_entry, tunnel, host_build, log, None)
    }

    pub(super) fn start_holding_machine_with(
        &self,
        id: &ProfileId,
        default_entry: &EntryRoute,
        tunnel: &dyn EntryTunnel,
        host_build: Option<&super::HostBuildPlanProvider>,
        log: super::LogPolicy,
        after_ssh: Option<&PostSshHook<'_>>,
    ) -> Result<StartOutcome, AppError> {
        if let Some(running) = self.up_already(id)? {
            return Ok(running);
        }
        let mut locked = Locked::take(self.store, id)?;
        let profile = locked.load()?;
        super::util::refuse_unfinished(self.store, id)?;
        if profile.is_direct_host() {
            return self.start_direct_host(id, locked, &profile, after_ssh);
        }
        let image = bootable_image(self.images, self.runtime)?;
        check_entry_ready(&profile, default_entry, self.vault, self.proxies)?;
        let mut state = self.store.state(id).step("load machine state")?;
        if state.image.as_deref() != Some(image.id.as_str()) {
            state.image = Some(image.id.clone());
            self.store.set_state(id, &state).step("save machine state")?;
        }
        let local_encrypted = profile.location.is_local() && profile.encrypted;
        let mounted_dir = self.mount_local_if_encrypted(&profile)?;
        let plain_disk = if mounted_dir.is_none() {
            Some(self.disks.ensure(id, &image, profile.resources.disk_mib).step("prepare the disk")?)
        } else {
            None
        };
        let launched = Cell::new(false);
        let started: Result<StartOutcome, AppError> = (|| {
            let disk = self.prepare_disk(&profile, &image, mounted_dir.as_deref(), plain_disk)?;
            let key = self.keys.ensure(id).step("prepare the ssh key")?;
            let root_uuid = || self.read_root_uuid(id, &image, &disk, mounted_dir.is_some());
            let mut provision_s = 0.0;
            let provisioned = state.applied_revision != Some(profile.device_revision);
            if provisioned {
                let t = Instant::now();
                let _ = resolve_exit(&profile, self.vault, self.proxies)?;
                let mut plan = BootPlan::new(
                    BootMode::Provision, &profile, anclav_domain::Exit::None,
                    &image, disk.clone(), key.clone(), &root_uuid()?,
                );
                plan.records = records_in(mounted_dir.as_deref());
                locked = match self.provision(id, locked, local_encrypted, &plan, &launched)? {
                    Some(kept_lock) => kept_lock,
                    None => Locked::take(self.store, id)?,
                };
                locked.load()?;
                state.applied_revision = Some(profile.device_revision);
                self.store.set_state(id, &state).step("save machine state")?;
                self.keys.forget_host_keys(id).step("forget the old host keys")?;
                provision_s = t.elapsed().as_secs_f64();
            }
            let t = Instant::now();
            let now = Profile {
                device: profile.device.clone(),
                device_revision: profile.device_revision,
                ..locked.load()?
            };
            if (now.location.is_local() && now.encrypted) != local_encrypted {
                return Err(failed(id, "start", "encryption state changed during startup"));
            }
            let uuid = root_uuid()?;
            let mut plan = self.build_run_plan(
                &now, &image, disk, key, &uuid, &mut state, default_entry, tunnel, host_build, log,
            )?;
            plan.records = records_in(mounted_dir.as_deref());
            self.store.set_state(id, &state).step("save machine state")?;
            self.runtime.start(id, &plan).step("start the machine")?;
            launched.set(true);
            drop(locked);
            self.await_ready(id, &state, provisioned, provision_s, t, after_ssh)
        })();
        if started.is_err() && self.stop_unless_someone_elses(id, launched.get()) {
            let _ = tunnel.stop_ssh_entry(id);
            let _ = tunnel.stop_exit_link(id);
            if local_encrypted {
                let _ = self.detach_local_if_stopped(id);
            }
        }
        started
    }

    /// Starts a non-KVM `DirectHost` VPS profile without requiring a local guest image,
    /// disk creation, or provisioning boot (ADR 0032).
    fn start_direct_host(
        &self,
        id: &ProfileId,
        locked: Locked<'_, S>,
        profile: &Profile,
        after_ssh: Option<&PostSshHook<'_>>,
    ) -> Result<StartOutcome, AppError> {
        let t = Instant::now();
        let secrets = if profile.agents_enabled {
            kept(self.vault, profile)?.sessions()
        } else {
            Vec::new()
        };
        let state = self.store.state(id).step("load machine state")?;
        let key = self.keys.ensure(id).step("prepare the ssh key")?;
        let mut plan = BootPlan::for_direct_host(profile, key, secrets);
        plan.idle = IdlePolicy {
            give_back_after: None,
            stop_after: None,
            keep_awake: false,
            browser_sleep_after: self.idle.browser_sleep_after,
        };
        let launched = Cell::new(false);
        let started: Result<StartOutcome, AppError> = (|| {
            self.runtime.start(id, &plan).step("start the machine")?;
            launched.set(true);
            drop(locked);
            let outcome = self.await_ready(id, &state, false, 0.0, t, after_ssh)?;
            if plan.idle.browser_sleep_after.is_some() {
                let _ = self.runtime.set_idle(id, plan.idle);
            }
            Ok(outcome)
        })();
        if started.is_err() {
            let _ = self.stop_unless_someone_elses(id, launched.get());
        }
        started
    }

    /// After a failed start: stops the machine, which also locks what the start
    /// unlocked (a server's container), unless a machine this start did not
    /// launch is up: another start's, never stopped from here.
    /// True when it stopped (what the start set up may go too).
    fn stop_unless_someone_elses(&self, id: &ProfileId, launched: bool) -> bool {
        if !launched && matches!(self.runtime.status(id), Ok(RuntimeStatus::Running { .. })) {
            return false;
        }
        let _ = self.runtime.stop(id, STOP_TIMEOUT);
        true
    }

    fn mount_local_if_encrypted(&self, profile: &Profile) -> Result<Option<PathBuf>, AppError> {
        if profile.location.is_local() && profile.encrypted {
            let disk_key = local_disk_key(self.vault, profile)?;
            Ok(Some(self.crypt.mount(&profile.id, &disk_key)?))
        } else {
            Ok(None)
        }
    }

    fn prepare_disk(
        &self,
        profile: &Profile,
        image: &BaseImage,
        mounted_dir: Option<&Path>,
        plain_disk: Option<PathBuf>,
    ) -> Result<PathBuf, AppError> {
        if let Some(mnt) = mounted_dir {
            self.disks
                .ensure_in(mnt, image, profile.resources.disk_mib)
                .step("prepare the disk")
        } else {
            Ok(plain_disk.unwrap_or_default())
        }
    }

    fn read_root_uuid(
        &self,
        id: &ProfileId,
        image: &BaseImage,
        disk: &Path,
        encrypted_local: bool,
    ) -> Result<String, AppError> {
        let on_disk = if encrypted_local {
            self.disks.root_fs_uuid_at(disk).step("read the disk")?
        } else {
            self.disks.root_fs_uuid(id).step("read the disk")?
        };
        Ok(on_disk.unwrap_or_else(|| image.base_fs_uuid.clone()))
    }

    #[expect(clippy::too_many_arguments, reason = "internal run-plan builder")]
    fn build_run_plan(
        &self,
        now: &Profile,
        image: &BaseImage,
        disk: PathBuf,
        key: String,
        root_uuid: &str,
        state: &mut MachineState,
        default_entry: &EntryRoute,
        tunnel: &dyn EntryTunnel,
        host_build: Option<&super::HostBuildPlanProvider>,
        log: super::LogPolicy,
    ) -> Result<BootPlan, AppError> {
        let secrets = kept(self.vault, now)?;
        let sessions = secrets.sessions();
        let mut exit = resolve_exit_with(now, secrets.exit, self.vault, self.proxies)?;
        // An SSH exit to a kept server goes through the machine's exit link,
        // which reaches the server the way it is kept (ADR 0034).
        let mut exit_link = false;
        if now.location.is_local()
            && let anclav_domain::Exit::Ssh(ssh) = &mut exit
        {
            exit_link = tunnel
                .start_exit_link(&now.id, ssh)
                .step("reach the SSH exit's server")?;
        }
        let mut plan =
            BootPlan::new(BootMode::Run, now, exit, image, disk, key, root_uuid).with_secrets(sessions);
        plan.network.exit_link = exit_link;
        plan.network.log_keep_days = log.keep_days.max(1);
        plan.network.log_file_mib = log.file_mib.clamp(1, 250);
        plan.idle = self.idle.for_profile(now.keep_awake);
        plan = attach_host_build(plan, now, host_build)?;
        let fonts = fonts_for(now, self.disks)?;
        plan.browser_fonts = fonts.as_ref().map(|(_, path)| path.clone());
        let mut booted_override = None;
        if plan.browser_layer.is_some()
            && now.location.is_local()
            && let Some(ov) = active_browser_override(self.images)?
        {
            plan.browser_override = Some(ov.disk);
            booted_override = Some(ov.sha256);
        }
        state.fonts = fonts.map(|(system, _)| system);
        state.browser_override = booted_override;
        state.presets = Some(now.presets.effective(now.agents_enabled));
        state.resources = Some(now.resources);
        state.components = Some(now.components.clone());
        state.host_build_mode = Some(if now.location.is_local() {
            now.host_build_mode
        } else {
            HostBuildMode::Off
        });
        state.persona_enabled = Some(now.persona_enabled);
        state.agents_enabled = Some(now.agents_enabled);
        state.journal = Some(now.journal);
        plan.network.entry = resolve_boot_entry(now, default_entry, self.vault, self.proxies, tunnel)?;
        Ok(plan)
    }

    fn await_ready(
        &self,
        id: &ProfileId,
        state: &MachineState,
        provisioned: bool,
        provision_s: f64,
        started: Instant,
        after_ssh: Option<&PostSshHook<'_>>,
    ) -> Result<StartOutcome, AppError> {
        let settled = self
            .runtime
            .wait_settled(id, BOOT_TIMEOUT)
            .step("wait for the machine")?;
        match settled {
            RuntimeStatus::Running {
                phase: MachinePhase::Ready,
                ..
            } => {
                if let Some(hook) = after_ssh {
                    hook(id)?;
                }
                self.forget_browser_data(id, state)?;
                crate::harness_permissions::reconcile_on_boot(
                    self.store,
                    self.images,
                    self.runtime,
                    id,
                    state,
                )?;
                Ok(StartOutcome::Started {
                    provisioned,
                    provision_s,
                    boot_s: started.elapsed().as_secs_f64(),
                })
            }
            other => Err(ended_as(id, "become ready", &other)),
        }
    }

    /// The browser's data a removal asked to delete while the machine was
    /// stopped (ADR 0018), deleted now that it is ready. One that fails stays
    /// asked for the next start: this one goes on.
    fn forget_browser_data(&self, id: &ProfileId, booted: &MachineState) -> Result<(), AppError> {
        if !booted.forget_browser_data || forget_data_now(self.runtime, id).is_err() {
            return Ok(());
        }
        let _locked = Locked::take(self.store, id)?;
        let mut state = self.store.state(id).step("load machine state")?;
        state.forget_browser_data = false;
        self.store.set_state(id, &state).step("save machine state")
    }
}

/// Where a machine keeps its records: in its encrypted container when it has
/// one mounted (W21-04); else its run folder (`None`).
fn records_in(mounted_dir: Option<&Path>) -> Option<PathBuf> {
    mounted_dir.map(|mnt| mnt.join(RECORDS_IN_CONTAINER))
}
