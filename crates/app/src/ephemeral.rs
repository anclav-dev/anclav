//! Disposable VM (`anclav run`) lifecycle helpers and expired ephemeral pruning.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anclav_domain::{
    Components, EntryOverride, ExitPin, HostBuildMode, JournalSettings, Location, Presets, Profile,
    ProfileId, PublicExit, ephemeral_profile_id,
};
use rand::Rng;

use crate::error::{AppError, StepExt};
use crate::ports::{
    HostInfo, LocalCrypt, MachineDisks, MachineRuntime, ProfileLock, ProfileStore, RuntimeStatus,
    SecretVault, SshKeys,
};
use crate::profiles::{ProfileService, changed};
use crate::stored::{Locked, update};

/// Maximum time waited when stopping an expired running ephemeral VM during housekeeping.
const EPHEMERAL_STOP_TIMEOUT: Duration = Duration::from_secs(10);
/// Retry cap when generating a collision-free `disp-<hex>` profile ID.
const MAX_EPHEMERAL_ID_ATTEMPTS: usize = 32;

/// Outcome of pruning expired disposable profiles.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PruneEphemeralReport {
    /// Expired ephemeral profiles that were stopped (if running) and deleted.
    pub pruned: Vec<ProfileId>,
    /// Expired ephemeral profiles whose session still holds them: their machine
    /// was stopped past its time; the session deletes them.
    pub stopped: Vec<ProfileId>,
    /// Profiles that could not be stopped or deleted, with the error summary.
    pub failed: Vec<(ProfileId, String)>,
}

/// Current Unix timestamp in whole seconds.
pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl<S: ProfileStore, H: HostInfo, V: SecretVault> ProfileService<'_, S, H, V> {
    /// Creates a fresh local disposable (`ephemeral = true`) Clean Linux profile:
    /// offline (`PublicExit::None`), browser off, persona off, agents off, vault off.
    /// Comes with its lease, taken before the profile exists: while the caller
    /// holds it, housekeeping leaves the profile to its session.
    pub fn create_ephemeral(
        &self,
        expires_at: Option<u64>,
        rng: &mut impl Rng,
    ) -> Result<(Profile, ProfileLock), AppError> {
        let device = self.draw(rng);
        device.validate()?;
        let resources = self.new_resources();
        resources.validate(self.host.limits())?;

        for _ in 0..MAX_EPHEMERAL_ID_ATTEMPTS {
            let id = ephemeral_profile_id(rng);
            let Some(lease) = self
                .store
                .try_lease(&id)
                .step("take the disposable profile's lease")?
            else {
                continue;
            };
            let name = id.as_str().to_owned();
            let profile = Profile {
                id,
                name,
                device: device.clone(),
                resources,
                device_revision: 1,
                exit: PublicExit::None,
                entry: EntryOverride::Inherit,
                exit_pin: ExitPin::Off,
                projects: Vec::new(),
                presets: Presets::default(),
                browser: None,
                components: Components::default(),
                // Leave unset unless secrets are actually stored, so offline
                // disposables never touch the secret vault on create or cleanup.
                vault_id: None,
                harnesses: std::collections::BTreeMap::new(),
                signs_in: std::collections::BTreeSet::new(),
                accounts: std::collections::BTreeMap::new(),
                forget_other_accounts: false,
                providers: std::collections::BTreeSet::new(),
                endpoints: Vec::new(),
                endpoint_keys: std::collections::BTreeSet::new(),
                claude_code_endpoint: None,
                variables: std::collections::BTreeSet::new(),
                location: Location::Local,
                runtime_mode: anclav_domain::ServerMode::MicroVm,
                encrypted: false,
                journal: JournalSettings::default(),
                folder: None,
                icon: None,
                color: None,
                host_build_mode: HostBuildMode::Off,
                persona_enabled: false,
                agents_enabled: false,
                vault_enabled: false,
                pinned_ports: Vec::new(),
                ephemeral: true,
                ephemeral_expires_at: expires_at,
                notes: None,
                tags: Vec::new(),
                keep_awake: false,
            };
            if self.store.create(&profile).step("save disposable profile")? {
                return Ok((profile, lease));
            }
        }
        Err(AppError::Exists("disposable profile id".to_owned()))
    }

    /// Converts an ephemeral profile into a permanent profile (`--keep`), clearing
    /// its disposable flag and expiry so housekeeping will never delete it.
    pub fn keep_ephemeral(&self, id: &ProfileId) -> Result<Profile, AppError> {
        changed(update(self.store, id, |profile| {
            profile.ephemeral = false;
            profile.ephemeral_expires_at = None;
            Ok(())
        }))
    }

    /// Stops (if still running) and deletes every expired ephemeral profile
    /// (`ephemeral_expires_at <= now_secs`), as well as any already-stopped
    /// ephemeral profile (even when `ephemeral_expires_at` is `None`, so crashed
    /// or tab-closed disposables never lock out their host directory). Only
    /// orphans: a disposable whose session still holds its lease (it may be
    /// stopped while being set up) is its session's to delete, but past its
    /// expiry its machine is stopped all the same (a session that is suspended
    /// or stuck must not keep it on the network beyond its time). A stopped orphan
    /// that has not expired keeps work not synced back yet (reported, not
    /// deleted). Never touches host project directories or permanent profiles.
    pub fn prune_expired_ephemeral(
        &self,
        now_secs: u64,
        runtime: &impl MachineRuntime,
        disks: &impl MachineDisks,
        keys: &impl SshKeys,
        crypt: &impl LocalCrypt,
    ) -> Result<PruneEphemeralReport, AppError> {
        let mut report = PruneEphemeralReport::default();
        for profile in self.list()? {
            if !profile.ephemeral {
                continue;
            }
            let lease = match self
                .store
                .try_lease(&profile.id)
                .step("take the disposable profile's lease")
            {
                Ok(lease) => lease,
                Err(err) => {
                    report.failed.push((profile.id, err.to_string()));
                    continue;
                }
            };
            // Reload under the profile's lock so a concurrent `--keep` cannot race
            // with stopping or deleting the profile (non-blocking for housekeeping).
            let locked = match Locked::try_take(self.store, &profile.id) {
                Ok(Some(locked)) => locked,
                Ok(None) => continue,
                Err(err) => {
                    report.failed.push((profile.id, err.to_string()));
                    continue;
                }
            };
            let fresh = match locked.load() {
                Ok(fresh) => fresh,
                Err(AppError::NotFound(_)) => continue,
                Err(err) => {
                    report.failed.push((profile.id.clone(), err.to_string()));
                    continue;
                }
            };
            if !fresh.ephemeral {
                continue;
            }
            let expired = fresh.is_expired_ephemeral(now_secs);
            let Some(_lease) = lease else {
                if expired {
                    stop_past_its_time(&profile.id, runtime, &mut report);
                }
                continue;
            };
            let status = match runtime.status(&profile.id).step("machine status") {
                Ok(status) => status,
                Err(err) => {
                    report.failed.push((profile.id.clone(), err.to_string()));
                    continue;
                }
            };
            let running = matches!(status, RuntimeStatus::Running { .. });
            if running && !expired {
                continue;
            }
            if running
                && let Err(err) = runtime
                    .stop(&profile.id, EPHEMERAL_STOP_TIMEOUT)
                    .step("stop expired disposable machine")
            {
                report.failed.push((profile.id.clone(), err.to_string()));
                continue;
            }
            match self.delete_locked(&locked, runtime, disks, keys, crypt, expired) {
                Ok(()) => report.pruned.push(profile.id.clone()),
                Err(AppError::NotFound(_)) => {}
                Err(err) => report.failed.push((profile.id.clone(), err.to_string())),
            }
        }
        Ok(report)
    }

    /// Convenience wrapper over [`Self::prune_expired_ephemeral`] using the current wall clock.
    pub fn prune_expired_ephemeral_now(
        &self,
        runtime: &impl MachineRuntime,
        disks: &impl MachineDisks,
        keys: &impl SshKeys,
        crypt: &impl LocalCrypt,
    ) -> Result<PruneEphemeralReport, AppError> {
        self.prune_expired_ephemeral(now_unix_secs(), runtime, disks, keys, crypt)
    }
}

/// Stops the running machine of an expired disposable its session still holds.
fn stop_past_its_time(id: &ProfileId, runtime: &impl MachineRuntime, report: &mut PruneEphemeralReport) {
    let stopped = runtime.status(id).step("machine status").and_then(|status| {
        if matches!(status, RuntimeStatus::Running { .. }) {
            runtime
                .stop(id, EPHEMERAL_STOP_TIMEOUT)
                .step("stop expired disposable machine")
                .map(|()| true)
        } else {
            Ok(false)
        }
    });
    match stopped {
        Ok(true) => report.stopped.push(id.clone()),
        Ok(false) => {}
        Err(err) => report.failed.push((id.clone(), err.to_string())),
    }
}

#[cfg(test)]
#[path = "ephemeral_tests.rs"]
mod tests;
