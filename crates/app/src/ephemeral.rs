//! Disposable VM (`anclav run`) lifecycle helpers and expired ephemeral pruning.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anclav_domain::{
    Components, EntryOverride, ExitPin, HostBuildMode, JournalSettings, Location, Presets, Profile,
    ProfileId, PublicExit, ephemeral_profile_id,
};
use rand::Rng;

use crate::error::{AppError, StepExt};
use crate::ports::{
    HostInfo, LocalCrypt, MachineDisks, MachineRuntime, ProfileStore, RuntimeStatus, SecretVault, SshKeys,
};
use crate::profiles::{ProfileService, changed};
use crate::stored::update;

/// Maximum time waited when stopping an expired running ephemeral VM during housekeeping.
const EPHEMERAL_STOP_TIMEOUT: Duration = Duration::from_secs(10);
/// Retry cap when generating a collision-free `disp-<hex>` profile ID.
const MAX_EPHEMERAL_ID_ATTEMPTS: usize = 32;

/// Outcome of pruning expired disposable profiles.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PruneEphemeralReport {
    /// Expired ephemeral profiles that were stopped (if running) and deleted.
    pub pruned: Vec<ProfileId>,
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
    pub fn create_ephemeral(&self, expires_at: Option<u64>, rng: &mut impl Rng) -> Result<Profile, AppError> {
        let device = self.draw(rng);
        device.validate()?;
        let resources = self.new_resources();
        resources.validate(self.host.limits())?;

        for _ in 0..MAX_EPHEMERAL_ID_ATTEMPTS {
            let id = ephemeral_profile_id(rng);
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
                return Ok(profile);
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
    /// or tab-closed disposables never lock out their host directory). Never
    /// touches host project directories, permanent profiles, or active running
    /// non-expired disposables.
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
            let status = match runtime.status(&profile.id).step("machine status") {
                Ok(status) => status,
                Err(err) => {
                    report.failed.push((profile.id, err.to_string()));
                    continue;
                }
            };
            let running = matches!(status, RuntimeStatus::Running { .. });
            if running && !profile.is_expired_ephemeral(now_secs) {
                continue;
            }
            if running
                && let Err(err) = runtime
                    .stop(&profile.id, EPHEMERAL_STOP_TIMEOUT)
                    .step("stop expired disposable machine")
            {
                report.failed.push((profile.id, err.to_string()));
                continue;
            }
            match self.delete_with_crypt(&profile.id, runtime, disks, keys, crypt, true) {
                Ok(()) => report.pruned.push(profile.id),
                Err(AppError::NotFound(_)) => {}
                Err(err) => report.failed.push((profile.id, err.to_string())),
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

#[cfg(test)]
mod tests {
    use anclav_domain::{EPHEMERAL_ID_PREFIX, Exit, Location, PublicExit};
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;
    use crate::fakes::{FakeDisks, FakeHost, FakeKeys, FakeStore, FakeVault, MultiRuntime};
    use crate::ports::NoopLocalCrypt;

    #[test]
    fn create_ephemeral_uses_clean_offline_local_defaults() {
        let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
        let svc = ProfileService::new(&store, &host, &vault);
        let mut rng = StdRng::seed_from_u64(11);

        let p = svc.create_ephemeral(Some(1_800_000_000), &mut rng).unwrap();
        assert!(p.id.as_str().starts_with(EPHEMERAL_ID_PREFIX));
        assert_eq!(p.name, p.id.as_str());
        assert!(p.ephemeral);
        assert_eq!(p.ephemeral_expires_at, Some(1_800_000_000));
        assert_eq!(p.location, Location::Local);
        assert_eq!(p.exit, PublicExit::None);
        assert!(!p.has_browser());
        assert!(p.browser.is_none());
        assert!(!p.persona_enabled);
        assert!(!p.agents_enabled);
        assert!(!p.vault_enabled);
        assert!(!p.encrypted);
        assert!(p.vault_id.is_none(), "offline ephemeral starts with no vault_id");
    }

    #[test]
    fn prune_expired_ephemeral_stops_running_expired_and_cleans_stopped_orphans() {
        let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
        let svc = ProfileService::new(&store, &host, &vault);
        let runtime = MultiRuntime::new(&store, &vault);
        let disks = FakeDisks::default();
        let keys = FakeKeys;
        let mut rng = StdRng::seed_from_u64(22);

        let now = 1_700_001_000;
        let permanent = svc.create("Permanent", &mut rng).unwrap();
        let expired_running = svc.create_ephemeral(Some(now - 60), &mut rng).unwrap();
        let expired_stopped = svc.create_ephemeral(Some(now), &mut rng).unwrap();
        let stopped_no_ttl = svc.create_ephemeral(None, &mut rng).unwrap();
        let active_future = svc.create_ephemeral(Some(now + 600), &mut rng).unwrap();
        let active_no_ttl = svc.create_ephemeral(None, &mut rng).unwrap();

        let _ = svc.set_exit(&expired_running.id, &Exit::System).unwrap();
        runtime.running.borrow_mut().insert(expired_running.id.clone());
        runtime.running.borrow_mut().insert(permanent.id.clone());
        runtime.running.borrow_mut().insert(active_future.id.clone());
        runtime.running.borrow_mut().insert(active_no_ttl.id.clone());

        let report = svc
            .prune_expired_ephemeral(now, &runtime, &disks, &keys, &NoopLocalCrypt)
            .unwrap();
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        assert_eq!(report.pruned.len(), 3);
        assert!(report.pruned.contains(&expired_running.id));
        assert!(report.pruned.contains(&expired_stopped.id));
        assert!(report.pruned.contains(&stopped_no_ttl.id));

        // Running expired VM and stopped orphans (including no-TTL) were deleted.
        assert!(!runtime.running.borrow().contains(&expired_running.id));
        assert!(svc.get(&expired_running.id).is_err());
        assert!(svc.get(&expired_stopped.id).is_err());
        assert!(svc.get(&stopped_no_ttl.id).is_err());

        // Permanent and active running non-expired ephemerals remain intact.
        assert!(svc.get(&permanent.id).is_ok());
        assert!(runtime.running.borrow().contains(&permanent.id));
        assert!(svc.get(&active_future.id).is_ok());
        assert!(svc.get(&active_no_ttl.id).is_ok());
    }

    #[test]
    fn keep_ephemeral_protects_profile_from_future_pruning() {
        let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
        let svc = ProfileService::new(&store, &host, &vault);
        let runtime = MultiRuntime::new(&store, &vault);
        let disks = FakeDisks::default();
        let keys = FakeKeys;
        let mut rng = StdRng::seed_from_u64(33);

        let disp = svc.create_ephemeral(Some(1_700_000_100), &mut rng).unwrap();
        let kept = svc.keep_ephemeral(&disp.id).unwrap();
        assert!(!kept.ephemeral);
        assert_eq!(kept.ephemeral_expires_at, None);

        let report = svc
            .prune_expired_ephemeral(u64::MAX, &runtime, &disks, &keys, &NoopLocalCrypt)
            .unwrap();
        assert!(report.pruned.is_empty());
        assert!(report.failed.is_empty());
        assert!(svc.get(&disp.id).is_ok());
    }

    #[test]
    fn offline_ephemeral_prunes_cleanly_even_when_vault_is_locked() {
        use crate::ports::PortResult;
        use anclav_domain::{ProfileSecrets, VaultId};

        struct LockedVault;
        impl SecretVault for LockedVault {
            fn get(&self, _: &VaultId) -> PortResult<ProfileSecrets> {
                Err("vault is locked".into())
            }
            fn set(&self, _: &VaultId, _: &ProfileSecrets) -> PortResult<()> {
                Err("vault is locked".into())
            }
            fn keys(&self) -> PortResult<Vec<VaultId>> {
                Err("vault is locked".into())
            }
        }

        let (store, host, vault) = (FakeStore::default(), FakeHost, LockedVault);
        let runtime_vault = FakeVault::default();
        let svc = ProfileService::new(&store, &host, &vault);
        let runtime = MultiRuntime::new(&store, &runtime_vault);
        let disks = FakeDisks::default();
        let keys = FakeKeys;
        let mut rng = StdRng::seed_from_u64(44);

        let disp = svc.create_ephemeral(None, &mut rng).unwrap();
        assert!(disp.vault_id.is_none());
        let report = svc
            .prune_expired_ephemeral(1_700_000_000, &runtime, &disks, &keys, &NoopLocalCrypt)
            .unwrap();
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        assert_eq!(report.pruned, vec![disp.id.clone()]);
        assert!(svc.get(&disp.id).is_err());
    }
}
