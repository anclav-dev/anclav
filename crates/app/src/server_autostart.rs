//! Server reboot detection and automatic machine restart (ADR 0019, Phase 6).
//!
//! Tracks which server profiles were started by the user (`wanted_running`) and
//! each server's last observed kernel `boot_id`. When a server's `boot_id`
//! changes and `server.auto_start` is enabled, restarts the wanted profiles
//! through [`MachineService::start_with_entry`], which unlocks any encrypted
//! containers from the local vault and feeds secrets over stdin.

use anclav_domain::{EntryRoute, Location, ProfileId, Server, ServerId};

use crate::entry::EntryTunnel;
use crate::error::{AppError, StepExt};
use crate::machines::{MachineService, StartOutcome};
use crate::ports::{
    ImageCatalog, MachineDisks, MachineRuntime, PortResult, ProfileStore, ProxyStore, ProxyVault,
    RuntimeStatus, SecretVault, SshKeys,
};

/// Result of comparing a freshly observed server `boot_id` against what was
/// last recorded on this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RebootCheck {
    /// First `boot_id` ever observed for this server; recorded without starting anything.
    FirstSeen,
    /// The server is still on the same kernel boot.
    SameBoot,
    /// The server rebooted (`boot_id` changed); returns profiles wanted running there.
    Rebooted { wanted: Vec<ProfileId> },
}

/// Persistent store of per-server `last_boot_id` and `wanted_running` profiles.
pub trait ServerAutoStartStore {
    fn mark_running(&self, server: &ServerId, profile: &ProfileId) -> PortResult<()>;
    fn mark_stopped(&self, server: &ServerId, profile: &ProfileId) -> PortResult<()>;
    fn forget_profile(&self, profile: &ProfileId) -> PortResult<()>;
    fn forget_server(&self, server: &ServerId) -> PortResult<()>;
    fn record_boot_id(&self, server: &ServerId, boot_id: &str) -> PortResult<RebootCheck>;
}

impl<T: ServerAutoStartStore + ?Sized> ServerAutoStartStore for std::sync::Arc<T> {
    fn mark_running(&self, server: &ServerId, profile: &ProfileId) -> PortResult<()> {
        (**self).mark_running(server, profile)
    }
    fn mark_stopped(&self, server: &ServerId, profile: &ProfileId) -> PortResult<()> {
        (**self).mark_stopped(server, profile)
    }
    fn forget_profile(&self, profile: &ProfileId) -> PortResult<()> {
        (**self).forget_profile(profile)
    }
    fn forget_server(&self, server: &ServerId) -> PortResult<()> {
        (**self).forget_server(server)
    }
    fn record_boot_id(&self, server: &ServerId, boot_id: &str) -> PortResult<RebootCheck> {
        (**self).record_boot_id(server, boot_id)
    }
}

/// Outcome of attempting to auto-start one profile after a server reboot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutoStartOutcome {
    Started,
    AlreadyRunning,
    Skipped,
    Failed(String),
}

/// Per-profile auto-start report entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileAutoStart {
    pub profile: ProfileId,
    pub outcome: AutoStartOutcome,
}

/// Result of handling a newly observed server `boot_id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BootIdResult {
    /// First observation, same boot, or no active wanted profiles on this server.
    NoAction,
    /// Server rebooted with `auto_start == true` and wanted profiles were processed.
    AutoStarted(Vec<ProfileAutoStart>),
    /// Server rebooted with `auto_start == false`; `wanted` lists server profiles
    /// still bound to this server that were running before the reboot.
    ManualRestartNeeded { wanted: Vec<ProfileId> },
}

/// Coordinates reboot detection and per-profile restarts for a server.
#[derive(Debug)]
pub struct ServerAutoStartService<'a, A> {
    pub store: &'a A,
}

impl<'a, A: ServerAutoStartStore> ServerAutoStartService<'a, A> {
    pub fn new(store: &'a A) -> Self {
        Self { store }
    }

    /// Records `boot_id` for `server` and, if the server rebooted, either restarts
    /// wanted profiles (`server.auto_start`) or reports the active wanted profiles
    /// that need manual restart (`!server.auto_start`).
    pub fn handle_boot_id<S, I, D, K, R, V, P>(
        &self,
        server: &Server,
        boot_id: &str,
        machines: &MachineService<'_, S, I, D, K, R, V, P>,
        default_entry: &EntryRoute,
        tunnel: &dyn EntryTunnel,
    ) -> Result<BootIdResult, AppError>
    where
        S: ProfileStore,
        I: ImageCatalog,
        D: MachineDisks,
        K: SshKeys,
        R: MachineRuntime,
        V: SecretVault + ProxyVault,
        P: ProxyStore,
    {
        // Always record boot_id first so `last_boot_id` stays current even when
        // `server.auto_start` is off (enabling it later won't trigger on an old reboot).
        let check = self
            .store
            .record_boot_id(&server.id, boot_id)
            .step("record server boot id")?;
        let RebootCheck::Rebooted { wanted } = check else {
            return Ok(BootIdResult::NoAction);
        };
        if !server.auto_start {
            let active = self.filter_active_wanted(&server.id, wanted, machines);
            return Ok(if active.is_empty() {
                BootIdResult::NoAction
            } else {
                BootIdResult::ManualRestartNeeded { wanted: active }
            });
        }
        if wanted.is_empty() {
            return Ok(BootIdResult::NoAction);
        }
        let results = self.start_wanted(&server.id, &wanted, machines, default_entry, tunnel);
        Ok(BootIdResult::AutoStarted(results))
    }

    /// Starts each wanted profile still bound to `server_id` that is currently stopped,
    /// unlocking any encrypted containers through [`MachineService::start_with_entry`].
    pub fn start_wanted<S, I, D, K, R, V, P>(
        &self,
        server_id: &ServerId,
        wanted: &[ProfileId],
        machines: &MachineService<'_, S, I, D, K, R, V, P>,
        default_entry: &EntryRoute,
        tunnel: &dyn EntryTunnel,
    ) -> Vec<ProfileAutoStart>
    where
        S: ProfileStore,
        I: ImageCatalog,
        D: MachineDisks,
        K: SshKeys,
        R: MachineRuntime,
        V: SecretVault + ProxyVault,
        P: ProxyStore,
    {
        let mut results = Vec::with_capacity(wanted.len());
        for pid in wanted {
            let outcome = self.start_one(server_id, pid, machines, default_entry, tunnel);
            results.push(ProfileAutoStart {
                profile: pid.clone(),
                outcome,
            });
        }
        results
    }

    fn filter_active_wanted<S, I, D, K, R, V, P>(
        &self,
        server_id: &ServerId,
        wanted: Vec<ProfileId>,
        machines: &MachineService<'_, S, I, D, K, R, V, P>,
    ) -> Vec<ProfileId>
    where
        S: ProfileStore,
        I: ImageCatalog,
        D: MachineDisks,
        K: SshKeys,
        R: MachineRuntime,
        V: SecretVault + ProxyVault,
        P: ProxyStore,
    {
        let mut active = Vec::with_capacity(wanted.len());
        for pid in wanted {
            match machines.store.load(&pid) {
                Ok(Some(profile)) if profile.location == Location::Server(server_id.clone()) => {
                    if !matches!(machines.status(&pid), Ok(RuntimeStatus::Running { .. })) {
                        active.push(pid);
                    }
                }
                Ok(Some(_)) => {
                    let _ = self.store.mark_stopped(server_id, &pid);
                }
                Ok(None) => {
                    let _ = self.store.forget_profile(&pid);
                }
                Err(_) => {}
            }
        }
        active
    }

    fn start_one<S, I, D, K, R, V, P>(
        &self,
        server_id: &ServerId,
        pid: &ProfileId,
        machines: &MachineService<'_, S, I, D, K, R, V, P>,
        default_entry: &EntryRoute,
        tunnel: &dyn EntryTunnel,
    ) -> AutoStartOutcome
    where
        S: ProfileStore,
        I: ImageCatalog,
        D: MachineDisks,
        K: SshKeys,
        R: MachineRuntime,
        V: SecretVault + ProxyVault,
        P: ProxyStore,
    {
        let profile = match machines.store.load(pid) {
            Ok(Some(profile)) => profile,
            Ok(None) => {
                let _ = self.store.forget_profile(pid);
                return AutoStartOutcome::Skipped;
            }
            Err(e) => return AutoStartOutcome::Failed(e.to_string()),
        };
        if profile.location != Location::Server(server_id.clone()) {
            let _ = self.store.mark_stopped(server_id, pid);
            return AutoStartOutcome::Skipped;
        }
        match machines.status(pid) {
            Ok(RuntimeStatus::Running { .. }) => return AutoStartOutcome::AlreadyRunning,
            Ok(RuntimeStatus::Stopped { .. }) => {}
            Err(e) => return AutoStartOutcome::Failed(e.to_string()),
        }
        match machines.start_with_entry(pid, default_entry, tunnel) {
            Ok(StartOutcome::Started { .. }) => AutoStartOutcome::Started,
            Ok(StartOutcome::AlreadyRunning { .. }) => AutoStartOutcome::AlreadyRunning,
            Err(e) => AutoStartOutcome::Failed(e.to_string()),
        }
    }
}

#[cfg(test)]
#[path = "server_autostart_tests.rs"]
mod tests;
