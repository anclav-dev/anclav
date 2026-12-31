//! Service constructors and machine lifecycle helpers wired onto [`Ctx`].

use std::sync::Arc;

use anclav_app::{
    AppError, BrowserService, EncryptProfileOutcome, EndpointService, FolderService, HarnessCacheService,
    HarnessService, ImageService, JournalService, MachineService, PanicLockOutcome, ProfileBundleService,
    ProfileService, ProfileStore, ProviderService, ProxyLibraryService, ReachService, ReviewService,
    ServerAutoStartStore, ServersService, SnapshotService, StartOutcome, TemplateService, panic_lock_local,
};
use anclav_domain::{EntryOverride, EntryRoute, Exit, ExitReach, Location, Profile, ProfileId, PublicExit};
use anclav_reach::ThroughExit;
use anclav_release::HttpHarnessDownloader;
use anclav_remote::{SshEntryTunnel, SshRemote};
use anclav_runtime_krun::HostLimits;
use anclav_ssh::{Login, SshUserData};
use anclav_store_fs::{
    FsBundles, FsFolderStore, FsHarnessCache, FsImages, FsKeys, FsProfiles, FsProxyStore, FsServers,
    FsSnapshots, FsTemplateStore, HdiutilLocalCrypt, SystemDiff, Vault,
};
use anyhow::Result;

use super::{Ctx, Disks, Runtime};

impl Ctx {
    pub fn profile_service(&self) -> ProfileService<'_, FsProfiles, HostLimits, Vault> {
        ProfileService::new(&self.profiles, &self.host, &self.vault)
    }

    pub fn snapshots(&self) -> SnapshotService<'_, FsProfiles, Runtime, HdiutilLocalCrypt, FsSnapshots> {
        SnapshotService {
            profiles: &self.profiles,
            runtime: &self.runtime,
            crypt: self.local_crypt.as_ref(),
            snapshots: &self.snapshots,
        }
    }

    pub fn ssh_user_data(&self) -> SshUserData<'_, Runtime, FsKeys> {
        SshUserData { ssh: &self.ssh, runtime: &self.runtime, keys: &self.keys }
    }
    pub fn bundles(&self) -> ProfileBundleService<'_, FsProfiles, HostLimits, Vault, Runtime, FsProxyStore, FsBundles> {
        ProfileBundleService {
            profiles: &self.profiles,
            host: &self.host,
            vault: &self.vault,
            runtime: &self.runtime,
            proxies: &self.proxies,
            bundles: &self.bundles,
        }
    }

    pub fn servers_service(&self) -> ServersService<'_, FsProfiles, FsServers, SshRemote, Vault> {
        ServersService {
            profiles: &self.profiles,
            servers: &self.servers,
            remote: &self.remote,
            vault: &self.vault,
        }
    }

    pub fn proxy_library(&self) -> ProxyLibraryService<'_, FsProxyStore, FsProfiles, Vault> {
        ProxyLibraryService {
            proxies: &self.proxies,
            profiles: &self.profiles,
            vault: &self.vault,
        }
    }

    pub fn folder_service(&self) -> FolderService<'_, FsFolderStore, FsProfiles> {
        FolderService::new(&self.folders, &self.profiles)
    }

    pub fn templates(&self) -> TemplateService<'_, FsTemplateStore> {
        TemplateService::new(&self.templates)
    }

    pub fn browser(&self) -> BrowserService<'_, FsProfiles, Runtime, FsImages> {
        let discard = self
            .settings
            .load()
            .unwrap_or_default()
            .idle
            .tab_discard_minutes();
        BrowserService::new(&self.profiles, &self.runtime, &self.images).with_tab_discard_minutes(discard)
    }

    /// Browser service with vault secrets prepared when `profile` runs on a server.
    pub fn browser_for(&self, profile: &Profile) -> BrowserService<'_, FsProfiles, Runtime, FsImages> {
        self.prepare_secrets_for_profile(profile);
        self.browser()
    }

    pub fn reach(&self) -> ReachService<'_, FsProfiles, Vault, ThroughExit, FsProxyStore, FsServers> {
        ReachService {
            servers: &self.servers,
            store: &self.profiles,
            vault: &self.vault,
            exits: &ThroughExit,
            proxies: &self.proxies,
        }
    }

    /// Checks exit reachability through the profile's effective fail-closed entry hop (ADR 0029).
    pub fn check_reach(&self, id: &ProfileId) -> Result<ExitReach, AppError> {
        let profile = self.profile_service().get(id)?;
        let default_entry = self
            .settings
            .load()
            .map_err(|e| AppError::at("read the settings", e))?
            .default_entry;
        let ssh_sock = self.layout.run(id).join(anclav_vmm_protocol::ENTRY_SSH_SOCKET);
        if profile.location.is_local() {
            self.prepare_secrets();
        }
        self.reach().check_with_entry(id, &default_entry, Some(&ssh_sock))
    }

    pub fn machines(
        &self,
    ) -> MachineService<'_, FsProfiles, FsImages, Disks, FsKeys, Runtime, Vault, FsProxyStore> {
        MachineService {
            store: &self.profiles,
            images: &self.images,
            disks: &self.disks,
            keys: &self.keys,
            runtime: &self.runtime,
            vault: &self.vault,
            proxies: &self.proxies,
            crypt: self.local_crypt.as_ref(),
            idle: self.settings.load().unwrap_or_default().idle.policy(),
        }
    }

    pub fn image_service(&self) -> ImageService<'_, FsImages, FsProfiles, Runtime> {
        ImageService {
            images: &self.images,
            store: &self.profiles,
            runtime: &self.runtime,
        }
    }

    pub fn harnesses(&self) -> HarnessService<'_, FsProfiles, FsImages, Runtime> {
        HarnessService {
            store: &self.profiles,
            images: &self.images,
            runtime: &self.runtime,
            cache: Some(&self.harness_cache),
            downloader: Some(&self.harness_downloader),
            default_entry: self.settings.load().ok().map(|s| s.default_entry),
        }
    }

    pub fn harness_cache_service(&self) -> HarnessCacheService<'_, FsHarnessCache, HttpHarnessDownloader> {
        HarnessCacheService { cache: &self.harness_cache, downloader: &self.harness_downloader }
    }
    pub fn journal(&self) -> JournalService<'_, FsProfiles, Runtime> {
        JournalService { store: &self.profiles, journal: &self.runtime }
    }
    pub fn review(&self) -> ReviewService<'_, FsProfiles, Runtime, SystemDiff> {
        ReviewService { store: &self.profiles, runtime: &self.runtime, diff: &SystemDiff }
    }

    pub fn endpoints(&self) -> EndpointService<'_, FsProfiles, FsImages, Runtime, Vault> {
        EndpointService {
            store: &self.profiles,
            images: &self.images,
            runtime: &self.runtime,
            vault: &self.vault,
        }
    }

    pub fn providers(&self) -> ProviderService<'_, FsProfiles, Runtime, Vault> {
        ProviderService {
            store: &self.profiles,
            runtime: &self.runtime,
            vault: &self.vault,
        }
    }

    /// SSH entry tunnel launcher for profiles whose effective entry is an SSH server (ADR 0029).
    /// Running machines' links that reach server `id` (or go through it) go
    /// its new way now; its old way's connections end (ADR 0034).
    pub(crate) fn relink_server(&self, id: &anclav_domain::ServerId) {
        if let Err(e) = anclav_app::EntryTunnel::relink(&self.entry_tunnel(), id) {
            eprintln!(
                "warning: a running machine reaching {id} reaches nothing until it is started again: {e}"
            );
        }
    }

    pub fn entry_tunnel(&self) -> SshEntryTunnel<FsServers, Arc<Vault>> {
        let layout = self.layout.clone();
        SshEntryTunnel::new(
            Arc::clone(&self.remote),
            self.servers.clone(),
            Arc::clone(&self.vault),
            self.layout.runs(),
            move |id| layout.run(id),
        )
    }

    /// Records a server profile's desired running state in `server_autostart`
    /// after a successful start or stop (matches desktop `servers_autostart.rs`).
    pub(crate) fn sync_server_autostart(&self, id: &ProfileId, running: bool) {
        if let Ok(Some(profile)) = self.profiles.load(id)
            && let Location::Server(sid) = &profile.location
        {
            if running {
                let _ = self.server_autostart.mark_running(sid, id);
            } else {
                let _ = self.server_autostart.mark_stopped(sid, id);
            }
        }
    }

    /// Starts a machine; its exit's secrets are made ready first when needed.
    pub fn start(&self, id: &ProfileId) -> Result<StartOutcome> {
        self.boot(id, false, true, Some(anclav_store_fs::START_SOURCE_CLI))
    }

    /// Stops a running machine (its projects synced first) and starts it again.
    pub fn restart(&self, id: &ProfileId) -> Result<StartOutcome> {
        self.boot(id, true, true, Some(anclav_store_fs::START_SOURCE_CLI))
    }

    fn boot(&self, id: &ProfileId, restart: bool, interactive: bool, start_source: Option<&'static str>) -> Result<StartOutcome> {
        // Never the defaults: they have no entry hop (W24-01).
        let settings = self.settings.load().map_err(anyhow::Error::from_boxed)?;
        let default_entry = settings.default_entry;
        let log = anclav_app::LogPolicy {
            keep_days: settings.connection_log_days.max(1),
            file_mib: anclav_store_fs::normalize_log_file_mib(settings.connection_log_file_mib),
        };
        let needs_secrets = self.profiles.load(id).ok().flatten().is_none_or(|p| {
            let entry = match &p.entry {
                EntryOverride::Inherit => !matches!(default_entry, EntryRoute::Off),
                EntryOverride::Off => false,
                EntryOverride::Custom(r) => !matches!(r, EntryRoute::Off),
            };
            p.encrypted
                || !p.location.is_local()
                || p.exit.has_secrets()
                || matches!(p.exit, PublicExit::Saved { .. })
                || !p.providers.is_empty()
                || !p.endpoint_keys.is_empty()
                || !p.variables.is_empty()
                || entry
        });
        if needs_secrets {
            if interactive {
                self.prepare_secrets();
            } else {
                self.prepare_secrets_noninteractive()?;
            }
        }
        let layout = self.layout.clone();
        let provider = move |profile: &Profile| crate::host_build::plan_for_profile(&layout, profile);
        let tunnel = self.entry_tunnel();
        let machines = self.machines();
        let bundles = self.bundles();
        let ssh_user_data = self.ssh_user_data();
        let apply_user_data = |pid: &ProfileId| bundles.apply_pending_user_data(pid, &ssh_user_data);
        crate::start::begin_start_source(self, id, start_source);
        let outcome = if restart {
            machines.restart_with_user_data(id, &default_entry, &tunnel, Some(&provider), log, &apply_user_data)
        } else {
            machines.start_with_user_data(id, &default_entry, &tunnel, Some(&provider), log, &apply_user_data)
        };
        crate::start::finish_start_source(self, id, start_source, matches!(outcome, Ok(StartOutcome::Started { .. })));
        let outcome = outcome?;
        self.sync_server_autostart(id, true);
        Ok(outcome)
    }

    /// Non-interactive variant of [`Self::start`] for `anclav proxy` and MCP:
    /// fails cleanly instead of prompting on `stdin` when secrets are locked,
    /// while still allowing unencrypted offline local profiles to start.
    pub fn start_noninteractive(&self, id: &ProfileId) -> Result<StartOutcome> {
        self.boot(id, false, false, None)
    }

    /// Stops a machine; prepares secrets first only when the profile runs on a server
    /// so local stops never trigger a password-manager prompt.
    pub fn stop(&self, id: &ProfileId) -> Result<()> {
        self.prepare_secrets_for_profile_id(id);
        anclav_store_fs::clear_start_source(&self.layout, id);
        self.machines().stop(id)?;
        self.sync_server_autostart(id, false);
        Ok(())
    }

    /// Rotates a running Tor profile's exit circuit live without restarting the VM.
    pub fn new_circuit(&self, id: &ProfileId) -> Result<()> {
        let profile = self.profile_service().get(id)?;
        self.prepare_secrets_for_profile(&profile);
        Ok(self.machines().new_tor_circuit(&profile.id)?)
    }

    /// Emergency panic lock: clears cached vault keys immediately, stops all
    /// running local machines, and detaches all mounted local encrypted containers.
    pub fn panic_lock_all(&self) -> Result<PanicLockOutcome> {
        self.vault.clear_memory_caches();
        let outcome = panic_lock_local(&self.profiles, self.runtime.local(), self.local_crypt.as_ref())?;
        Ok(outcome)
    }

    /// Encrypts an existing stopped local profile's disk in place with AES-256.
    pub fn encrypt_profile(&self, id: &ProfileId) -> Result<EncryptProfileOutcome> {
        self.prepare_secrets();
        Ok(self.profile_service().encrypt_local_profile(
            id,
            &self.runtime,
            &self.disks,
            self.local_crypt.as_ref(),
            &self.snapshots,
        )?)
    }

    /// Clones a stopped local profile (APFS `CoW` or fresh encrypted container) with a fresh identity.
    pub fn clone_profile(&self, src_id: &ProfileId, name: Option<&str>, accounts: bool) -> Result<Profile> {
        if let Ok(Some(profile)) = self.profiles.load(src_id)
            && profile.encrypted
        {
            self.prepare_secrets();
        }
        Ok(self.profile_service().clone_with_accounts(
            src_id,
            name,
            accounts,
            &self.runtime,
            &self.disks,
            self.local_crypt.as_ref(),
        )?)
    }

    /// Deletes a profile, detaches any local encrypted container, and retires any SSH exit key.
    pub fn delete_profile(&self, id: &ProfileId, force: bool) -> Result<()> {
        let existing = self.profiles.load(id).ok().flatten();
        let has_ssh = existing.as_ref().is_some_and(|p| matches!(p.exit, PublicExit::Ssh(_)));
        let needs_secrets = existing
            .as_ref()
            .is_none_or(|p| p.vault_id.is_some() || p.encrypted || !p.location.is_local() || has_ssh);
        if needs_secrets {
            self.prepare_secrets();
        }
        let saved = has_ssh.then(|| self.snapshot_ssh_exit(id)).flatten();
        let svc = self.profile_service();
        svc.delete_with_crypt(id, &self.runtime, &self.disks, &self.keys, self.local_crypt.as_ref(), force)?;
        if let Some(old) = saved {
            let _ = self.servers_service().retire_exit_key(&old, &Exit::None);
        }
        Ok(())
    }

    pub fn login(&self, profile: &Profile) -> Result<Login> {
        if !profile.location.is_local() {
            self.prepare_secrets_for_profile(profile);
            // Ensure the server master and forwarded `ssh.sock` are active before ssh starts.
            let _ = self.runtime.status_for(profile);
        }
        self.ssh
            .login(profile, &self.runtime, &self.keys)
            .map_err(anyhow::Error::from_boxed)
    }

    /// Stops (if running) and deletes any expired disposable profiles left by
    /// crashed `anclav run` sessions. Never touches host project dirs.
    pub fn prune_expired_ephemeral(&self) -> Result<anclav_app::PruneEphemeralReport> {
        let report = self.profile_service().prune_expired_ephemeral_now(
            &self.runtime,
            &self.disks,
            &self.keys,
            self.local_crypt.as_ref(),
        )?;
        for pid in &report.pruned {
            let _ = self.server_autostart.forget_profile(pid);
            let _ = crate::host_build::revoke_profile(self, pid);
        }
        if !report.pruned.is_empty() {
            self.refresh_ssh_config_if_enabled();
        }
        Ok(report)
    }
}

#[cfg(test)]
#[path = "ctx_services_tests.rs"]
mod tests;
