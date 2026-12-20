//! Starting and stopping a profile's machine. A changed device is applied by a
//! provisioning boot first; a machine that is already up is reused (warm start).

use std::time::Duration;

use anclav_domain::{EntryRoute, ExitAddress, IdleReason, Profile, ProfileId, SyncReport};

#[cfg(test)]
use crate::boot::BootMode;
use crate::boot::{IdlePolicy, ProjectPlan};
use crate::browser_update::active_browser_override_sha256;
#[cfg(test)]
use crate::entry::NoEntryTunnel;
use crate::entry::{EntryTunnel, check_entry_ready};
use crate::error::{AppError, StepExt};
use crate::ports::{
    ImageCatalog, LocalCrypt, MachineDisks, MachinePhase, MachineRuntime, ProfileStore, ProxyStore,
    ProxyVault, RuntimeStatus, SecretVault, SshKeys,
};
use crate::profiles::local_disk_key;
use crate::since_boot::SinceBoot;
use crate::stored::{load, resolve_exit, resolve_public_exit, update};

const BOOT_TIMEOUT: Duration = Duration::from_secs(30);
const STOP_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StartOutcome {
    /// The machine was already up, with what changed since it booted.
    AlreadyRunning { changed: SinceBoot },
    /// Booted; `provisioned` when a changed device was applied first.
    Started {
        provisioned: bool,
        provision_s: f64,
        boot_s: f64,
    },
}

#[derive(Debug)]
pub struct MachineService<'a, S, I, D, K, R, V, P> {
    pub store: &'a S,
    pub images: &'a I,
    pub disks: &'a D,
    pub keys: &'a K,
    pub runtime: &'a R,
    pub vault: &'a V,
    pub proxies: &'a P,
    /// Local encrypted container adapter (macOS AES-256 APFS sparsebundle).
    pub crypt: &'a dyn LocalCrypt,
    /// What machines started from here do when nobody uses them.
    pub idle: IdlePolicy,
}

#[path = "machines_boot.rs"]
mod boot;

#[path = "machines_util.rs"]
mod util;

pub(crate) use util::bootable_image;
pub use util::{HostBuildPlanProvider, LogPolicy, ModeTake};
use util::{attach_host_build, ended_as, failed};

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
    pub fn status(&self, id: &ProfileId) -> Result<RuntimeStatus, AppError> {
        self.runtime.status(id).step("machine status")
    }

    /// The status once the running machine checked its exit again.
    pub fn check_exit(&self, id: &ProfileId) -> Result<RuntimeStatus, AppError> {
        self.runtime.check_exit(id).step("check the machine's exit")
    }

    /// Where the running machine's exit is (`again`: asked anew, one request
    /// through the exit); none while it is stopped.
    pub fn exit_address(&self, id: &ProfileId, again: bool) -> Result<Option<ExitAddress>, AppError> {
        self.runtime
            .exit_address(id, again)
            .step("ask where the machine's exit is")
    }

    /// Rotates the running machine's embedded Tor circuit so new connections use
    /// a fresh exit circuit and exit IP.
    pub fn new_tor_circuit(&self, id: &ProfileId) -> Result<(), AppError> {
        self.runtime
            .new_tor_circuit(id)
            .step("rotate the machine's Tor circuit")
    }

    /// What the machine's disk really takes on this computer; none before it
    /// was made.
    pub fn disk_bytes(&self, id: &ProfileId) -> Result<Option<u64>, AppError> {
        if let Ok(Some(profile)) = self.store.load(id) {
            if profile.is_direct_host() {
                return Ok(None);
            }
            if profile.location.is_local() && profile.encrypted {
                let bytes = self.crypt.disk_usage_bytes(id);
                return Ok((bytes > 0).then_some(bytes));
            }
        }
        self.disks.used_bytes(id).step("read the disk's size")
    }

    /// The status the machine last reported, without waking it.
    pub fn reported_status(&self, id: &ProfileId) -> Result<RuntimeStatus, AppError> {
        self.runtime.reported_status(id).step("machine status")
    }

    /// What of `profile` changed since its machine (in `status`) booted.
    pub fn since_boot(&self, profile: &Profile, status: &RuntimeStatus) -> Result<SinceBoot, AppError> {
        if profile.is_direct_host() || matches!(status, RuntimeStatus::Stopped { .. }) {
            return Ok(SinceBoot::default());
        }
        let booted = self.store.state(&profile.id).step("load machine state")?;
        let current_exit = resolve_public_exit(&profile.exit, self.proxies)?;
        let current_image = self.images.current().step("read the current image")?;
        let active_override = active_browser_override_sha256(current_image.as_ref(), self.images)?;
        Ok(SinceBoot::of_resolved(profile, &current_exit, status, &booted)
            .with_fonts(profile, &booted, self.disks)?
            .with_browser_override(profile, &booted, active_override.as_deref()))
    }

    /// Whether the running machine booted from an image other than the current
    /// one (a newer import since): its kernel and layers stay as they were
    /// until a restart. A stopped machine, or one with no record, is not.
    pub fn image_older(&self, id: &ProfileId, status: &RuntimeStatus) -> Result<bool, AppError> {
        if let RuntimeStatus::Stopped { .. } = status {
            return Ok(false);
        }
        let Some(booted) = self.store.state(id).step("load machine state")?.image else {
            return Ok(false);
        };
        let current = self.images.current().step("read the current image")?;
        Ok(current.is_some_and(|c| c.id != booted))
    }

    /// A project's last report with every path (the status lists only a few).
    pub fn project_report(&self, id: &ProfileId, name: &str) -> Result<Option<SyncReport>, AppError> {
        self.runtime.project_report(id, name).step("project report")
    }

    /// Waits for a machine that boots to be ready (at most as long as a start
    /// waits); one that stops instead is not running.
    pub fn wait_ready(&self, id: &ProfileId) -> Result<(), AppError> {
        match self
            .runtime
            .wait_settled(id, BOOT_TIMEOUT)
            .step("wait for the machine")?
        {
            RuntimeStatus::Running {
                phase: MachinePhase::Ready,
                ..
            } => Ok(()),
            _ => Err(AppError::NotRunning(id.clone())),
        }
    }

    /// Gives every running machine this service's idle policy combined with each
    /// profile's `keep_awake` flag (`DirectHost` profiles receive only `browser_sleep_after`).
    pub fn apply_idle(&self) -> Result<(), AppError> {
        self.apply_idle_with_power(self.idle, self.idle)
    }

    /// Applies `local_idle` strictly to local microVM profiles (never touching remote
    /// KVM or `DirectHost` control sockets), continuing past individual errors so one
    /// failing profile never blocks the rest.
    pub fn apply_local_idle(&self, local_idle: IdlePolicy) -> Result<(), AppError> {
        let mut first_err = None;
        for profile in self.store.list().step("list profiles")? {
            if !profile.location.is_local() || profile.is_direct_host() {
                continue;
            }
            if let Err(err) = self
                .runtime
                .set_idle(&profile.id, local_idle.for_profile(profile.keep_awake))
                .step("give the machine its idle policy")
            {
                first_err.get_or_insert(err);
            }
        }
        first_err.map_or(Ok(()), Err)
    }

    /// Applies separate local and remote idle policies across all running profiles:
    /// local profiles receive `local_idle` (e.g. shorter battery timeout), remote KVM
    /// profiles receive `remote_idle`, and `DirectHost` profiles receive only
    /// `remote_idle.browser_sleep_after`. Continues past individual errors so one
    /// unreachable server never blocks remaining profiles.
    pub fn apply_idle_with_power(
        &self,
        local_idle: IdlePolicy,
        remote_idle: IdlePolicy,
    ) -> Result<(), AppError> {
        let mut first_err = None;
        for profile in self.store.list().step("list profiles")? {
            let policy = if profile.is_direct_host() {
                IdlePolicy {
                    give_back_after: None,
                    stop_after: None,
                    keep_awake: false,
                    browser_sleep_after: remote_idle.browser_sleep_after,
                }
            } else if profile.location.is_local() {
                local_idle.for_profile(profile.keep_awake)
            } else {
                remote_idle.for_profile(profile.keep_awake)
            };
            if let Err(err) = self
                .runtime
                .set_idle(&profile.id, policy)
                .step("give the machine its idle policy")
            {
                first_err.get_or_insert(err);
            }
        }
        first_err.map_or(Ok(()), Err)
    }

    /// Renews (`active = true`) or releases (`active = false`) a browser viewer lease
    /// on a running machine (including `DirectHost`).
    pub fn browser_viewer(&self, id: &ProfileId, active: bool) -> Result<(), AppError> {
        let _ = load(self.store, id)?;
        self.runtime
            .browser_viewer(id, active)
            .step("update browser viewer lease")
    }

    /// Updates a profile's `keep_awake` override, persists it, and pushes the
    /// combined idle policy to any running non-`DirectHost` machine.
    pub fn set_keep_awake(&self, id: &ProfileId, keep_awake: bool) -> Result<Profile, AppError> {
        let (profile, ()) = update(self.store, id, |p| {
            p.keep_awake = keep_awake;
            Ok(())
        })?;
        if !profile.is_direct_host() {
            self.runtime
                .set_idle(&profile.id, self.idle.for_profile(profile.keep_awake))
                .step("give the machine its idle policy")?;
        }
        Ok(profile)
    }

    /// Reports host-observed activity on a running machine; no-op for `DirectHost`.
    pub fn touch_activity(&self, id: &ProfileId, reason: IdleReason) -> Result<(), AppError> {
        let profile = load(self.store, id)?;
        if profile.is_direct_host() {
            return Ok(());
        }
        self.runtime
            .touch_activity(id, reason)
            .step("report machine activity")
    }

    /// Postpones a running machine's idle auto-stop by `duration`; `false` for `DirectHost` or stopped.
    pub fn snooze_idle(&self, id: &ProfileId, duration: Duration) -> Result<bool, AppError> {
        let profile = load(self.store, id)?;
        if profile.is_direct_host() {
            return Ok(false);
        }
        self.runtime
            .snooze_idle(id, duration)
            .step("snooze the machine's idle timer")
    }

    /// Stops the machine at once; it does not wait for a start in flight (its
    /// machine lock), so stopping is how a boot is called off.
    pub fn stop(&self, id: &ProfileId) -> Result<(), AppError> {
        self.runtime.stop(id, STOP_TIMEOUT).step("stop the machine")?;
        self.detach_local_if_stopped(id)
    }

    /// Acquires the profile lock, verifies the machine is stopped, and detaches its
    /// local encrypted container so a concurrent `start` can never have its disk pulled.
    pub(crate) fn detach_local_if_stopped(&self, id: &ProfileId) -> Result<(), AppError> {
        let Some(profile) = self.store.load(id).step("load profile")? else {
            return Ok(());
        };
        if !profile.location.is_local() || !profile.encrypted {
            return Ok(());
        }
        let _lock = self.store.lock(id).step("lock profile")?;
        if matches!(
            self.runtime.status(id).step("machine status")?,
            RuntimeStatus::Stopped { .. }
        ) {
            self.crypt.detach(id)?;
        }
        Ok(())
    }

    pub fn restart_with_log(
        &self,
        id: &ProfileId,
        default_entry: &EntryRoute,
        tunnel: &dyn EntryTunnel,
        host_build: Option<&HostBuildPlanProvider>,
        log: LogPolicy,
    ) -> Result<StartOutcome, AppError> {
        // Held from the stop to the end of the boot: no other start or restart
        // comes in between (the stop's own profile lock is let go before the start).
        let _machine = self
            .store
            .machine_lock(id)
            .step("wait for the machine's other start")?;
        let profile = load(self.store, id)?;
        // A start refused for a reason known now leaves the machine running.
        self.runtime.can_start(id).step("check the machine can start")?;
        if profile.is_direct_host() {
            self.stop(id)?;
            return self.start_holding_machine(id, default_entry, tunnel, host_build, log);
        }
        bootable_image(self.images, self.runtime)?;
        resolve_exit(&profile, self.vault, self.proxies)?;
        check_entry_ready(&profile, default_entry, self.vault, self.proxies)?;
        if profile.location.is_local() && profile.encrypted {
            let _ = local_disk_key(self.vault, &profile)?;
        }
        self.stop(id)?;
        let _ = tunnel.stop_ssh_entry(id);
        let _ = tunnel.stop_exit_link(id);
        self.start_holding_machine(id, default_entry, tunnel, host_build, log)
    }

    /// Gives a running machine the profile's projects now; true when it was running
    /// (a stopped one gets them on its next start).
    pub fn update_projects(&self, id: &ProfileId) -> Result<bool, AppError> {
        let profile = self
            .store
            .load(id)
            .step("load profile")?
            .ok_or_else(|| AppError::NotFound(id.clone()))?;
        match self.status(id)? {
            status @ RuntimeStatus::Running {
                phase: MachinePhase::Ready,
                ..
            } => {
                let plans = ProjectPlan::of(&profile, &status.identity(&profile).user);
                self.runtime
                    .set_projects(id, &plans)
                    .step("update the projects")?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// Opens a one-way `127.0.0.1` forward to `guest_port` in a running local machine
    /// and returns the bound host loopback port (ADR 0023).
    pub fn port_open(&self, id: &ProfileId, guest_port: u16) -> Result<u16, AppError> {
        anclav_domain::validate_port(guest_port)?;
        let profile = load(self.store, id)?;
        if !profile.location.is_local() && !profile.is_direct_host() {
            return Err(AppError::OnServer(id.clone()));
        }
        self.runtime.port_open(id, guest_port).step("open forwarded port")
    }

    /// Closes an active host loopback forward for `guest_port` in a running local machine.
    pub fn port_close(&self, id: &ProfileId, guest_port: u16) -> Result<(), AppError> {
        anclav_domain::validate_port(guest_port)?;
        let profile = load(self.store, id)?;
        if !profile.location.is_local() && !profile.is_direct_host() {
            return Err(AppError::OnServer(id.clone()));
        }
        self.runtime
            .port_close(id, guest_port)
            .step("close forwarded port")
    }
}

#[cfg(test)]
#[path = "machines_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "machines_idle_tests.rs"]
mod idle_tests;

#[cfg(test)]
#[path = "machines_image_tests.rs"]
mod image_tests;

#[cfg(test)]
#[path = "machines_host_build_tests.rs"]
mod host_build_tests;
