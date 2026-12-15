//! Provisioning and boot execution for [`MachineService`].

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anclav_domain::{EntryRoute, HostBuildMode, Profile, ProfileId};

use crate::boot::{BootMode, BootPlan, IdlePolicy};
use crate::browser_install::forget_data_now;
use crate::browser_update::active_browser_override;
use crate::entry::{EntryTunnel, check_entry_ready, resolve_boot_entry};
use crate::error::{AppError, StepExt};
use crate::ports::{
    BaseImage, ImageCatalog, MachineDisks, MachinePhase, MachineRuntime, MachineState, ProfileStore,
    ProxyStore, ProxyVault, RuntimeStatus, SecretVault, SshKeys,
};
use crate::profiles::local_disk_key;
use crate::since_boot::fonts_for;
use crate::stored::{Locked, kept, resolve_exit, resolve_exit_with};

use super::{
    BOOT_TIMEOUT, MachineService, STOP_TIMEOUT, StartOutcome, attach_host_build, bootable_image, ended_as,
    failed,
};

/// Provisioning grows the disk and writes a few files; it takes 2–4 s.
const PROVISION_TIMEOUT: Duration = Duration::from_secs(90);
/// After reporting the device applied, the guest powers itself off.
const POWER_OFF_TIMEOUT: Duration = Duration::from_secs(30);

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
    pub fn start_with_host_build(
        &self,
        id: &ProfileId,
        default_entry: &EntryRoute,
        tunnel: &dyn EntryTunnel,
        host_build: Option<&super::HostBuildPlanProvider>,
    ) -> Result<StartOutcome, AppError> {
        let mut locked = Locked::take(self.store, id)?;
        let profile = locked.load()?;
        match self.status(id)? {
            status @ RuntimeStatus::Running {
                phase: MachinePhase::Ready,
                ..
            } => {
                let changed = self.since_boot(&profile, &status)?;
                return Ok(StartOutcome::AlreadyRunning { changed });
            }
            RuntimeStatus::Running { phase, .. } => {
                return Err(failed(id, "start", format!("it is already running ({phase:?})")));
            }
            RuntimeStatus::Stopped { .. } => {}
        }
        if profile.is_direct_host() {
            return self.start_direct_host(id, locked, &profile);
        }
        let image = bootable_image(self.images, self.runtime)?;
        check_entry_ready(&profile, default_entry, self.vault)?;
        let mut state = self.store.state(id).step("load machine state")?;
        if state.image.as_deref() != Some(image.id.as_str()) {
            state.image = Some(image.id.clone());
            self.store.set_state(id, &state).step("save machine state")?;
        }
        let local_encrypted = profile.location.is_local() && profile.encrypted;
        let mounted_dir = self.mount_local_if_encrypted(&profile)?;
        let plain_disk = if mounted_dir.is_none() {
            Some(
                self.disks
                    .ensure(id, &image, profile.resources.disk_mib)
                    .step("prepare the disk")?,
            )
        } else {
            None
        };
        let started: Result<StartOutcome, AppError> = (|| {
            let disk = self.prepare_disk(&profile, &image, mounted_dir.as_deref(), plain_disk)?;
            let key = self.keys.ensure(id).step("prepare the ssh key")?;
            let root_uuid = || self.read_root_uuid(id, &image, &disk, mounted_dir.is_some());

            let mut provision_s = 0.0;
            let provisioned = state.applied_revision != Some(profile.device_revision);
            if provisioned {
                let t = Instant::now();
                // Validate exit secrets before spending time provisioning, but pass Exit::None
                // so the offline provisioning boot never probes the exit proxy directly.
                let _ = resolve_exit(&profile, self.vault, self.proxies)?;
                let plan = BootPlan::new(
                    BootMode::Provision,
                    &profile,
                    anclav_domain::Exit::None,
                    &image,
                    disk.clone(),
                    key.clone(),
                    &root_uuid()?,
                );
                locked = match self.provision(id, locked, local_encrypted, &plan)? {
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
            let plan = self.build_run_plan(
                &now,
                &image,
                disk,
                key,
                &uuid,
                &mut state,
                default_entry,
                tunnel,
                host_build,
            )?;
            self.store.set_state(id, &state).step("save machine state")?;
            self.runtime.start(id, &plan).step("start the machine")?;
            drop(locked);
            self.await_ready(id, &state, provisioned, provision_s, t)
        })();
        if started.is_err() {
            let _ = self.runtime.stop(id, STOP_TIMEOUT);
            let _ = tunnel.stop_ssh_entry(id);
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
        let started: Result<StartOutcome, AppError> = (|| {
            self.runtime.start(id, &plan).step("start the machine")?;
            drop(locked);
            let outcome = self.await_ready(id, &state, false, 0.0, t)?;
            if plan.idle.browser_sleep_after.is_some() {
                let _ = self.runtime.set_idle(id, plan.idle);
            }
            Ok(outcome)
        })();
        if started.is_err() {
            let _ = self.runtime.stop(id, STOP_TIMEOUT);
        }
        started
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
    ) -> Result<BootPlan, AppError> {
        let secrets = kept(self.vault, now)?;
        let sessions = secrets.sessions();
        let exit = resolve_exit_with(now, secrets.exit, self.vault, self.proxies)?;
        let mut plan =
            BootPlan::new(BootMode::Run, now, exit, image, disk, key, root_uuid).with_secrets(sessions);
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
        plan.network.entry = resolve_boot_entry(now, default_entry, self.vault, tunnel)?;
        Ok(plan)
    }

    fn await_ready(
        &self,
        id: &ProfileId,
        state: &MachineState,
        provisioned: bool,
        provision_s: f64,
        started: Instant,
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

    /// Boots `plan` to apply the device; returns once the guest applied it and powered
    /// off. The agent's report decides: a failure stops the machine at once instead
    /// of waiting out the timeout. When `keep_lock` is true (local encrypted profiles),
    /// the profile lock stays held across provisioning so the mounted container is
    /// never left unlocked and unguarded between Provision and Run boots.
    fn provision<'a>(
        &self,
        id: &ProfileId,
        locked: Locked<'a, S>,
        keep_lock: bool,
        plan: &BootPlan,
    ) -> Result<Option<Locked<'a, S>>, AppError> {
        self.runtime.start(id, plan).step("start the provisioning boot")?;
        let kept_lock = if keep_lock {
            Some(locked)
        } else {
            drop(locked);
            None
        };
        let applied = |r: Option<u32>| r == Some(plan.guest.revision);
        let settled = self
            .runtime
            .wait_settled(id, PROVISION_TIMEOUT)
            .step("wait for provisioning")?;
        let outcome = match settled {
            RuntimeStatus::Running {
                phase: MachinePhase::Applied,
                applied_revision,
                ..
            } if applied(applied_revision) => self
                .runtime
                .wait_stopped(id, POWER_OFF_TIMEOUT)
                .step("wait for the power-off")?,
            other => other,
        };
        match outcome {
            RuntimeStatus::Stopped {
                last: Some(MachinePhase::Applied),
                applied_revision,
                ..
            } if applied(applied_revision) => Ok(kept_lock),
            other => Err(ended_as(id, "apply its device", &other)),
        }
    }
}
