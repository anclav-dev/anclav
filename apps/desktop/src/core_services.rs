//! Service factories and machine/SSH helpers on [`Core`].

use std::sync::Arc;

use anclav_app::{
    AppError, BrowserLoginsService, BrowserService, EndpointService, FileService, FolderService,
    HarnessCacheService, HarnessService, ImageService, JournalService, LocalCrypt, MachineRuntime,
    MachineService, ProfileBundleService, ProfileService, ProfileStore, ProfileVaultService, ProviderService,
    ProxyLibraryService, ReachService, ReviewService, RuntimeStatus, ServersService, SnapshotService,
    StartOutcome, TemplateService,
};
use anclav_domain::{Profile, ProfileId};
use anclav_reach::ThroughExit;
use anclav_release::HttpHarnessDownloader;
use anclav_remote::{SshEntryTunnel, SshRemote};
use anclav_runtime_krun::HostLimits;
use anclav_ssh::{Login, SshUserData};
use anclav_store_fs::{
    FsBundles, FsFolderStore, FsHarnessCache, FsHostFiles, FsImages, FsKeys, FsProfiles, FsProxyStore,
    FsServers, FsSnapshots, FsTemplateStore, HdiutilLocalCrypt, Settings, SystemDiff, Vault,
};

use crate::error::{Code, CommandError};

use super::{Core, Disks, Runtime};

impl Core {
    pub fn settings(&self) -> Result<Settings, CommandError> {
        self.settings.load().map_err(CommandError::from)
    }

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

    pub fn profile_vault(&self) -> ProfileVaultService<'_, FsProfiles, Vault> {
        ProfileVaultService {
            store: &self.profiles,
            vault: &self.vault,
        }
    }

    pub fn browser_logins(&self) -> BrowserLoginsService<'_, FsProfiles, Runtime> {
        BrowserLoginsService {
            store: &self.profiles,
            runtime: &self.runtime,
        }
    }

    pub fn ssh_user_data(&self) -> SshUserData<'_, Runtime, FsKeys> {
        SshUserData {
            ssh: &self.ssh,
            runtime: &self.runtime,
            keys: &self.keys,
        }
    }

    pub fn bundles(
        &self,
    ) -> ProfileBundleService<'_, FsProfiles, HostLimits, Vault, Runtime, FsProxyStore, FsBundles> {
        ProfileBundleService {
            profiles: &self.profiles,
            host: &self.host,
            vault: &self.vault,
            runtime: &self.runtime,
            proxies: &self.proxies,
            bundles: &self.bundles,
        }
    }

    pub fn folders(&self) -> FolderService<'_, FsFolderStore, FsProfiles> {
        FolderService::new(&self.folders, &self.profiles)
    }

    pub fn templates(&self) -> TemplateService<'_, FsTemplateStore> {
        TemplateService::new(&self.templates)
    }

    pub fn browser(&self) -> BrowserService<'_, FsProfiles, Runtime, FsImages> {
        let tab_discard_minutes = self
            .settings
            .load()
            .unwrap_or_default()
            .idle
            .tab_discard_minutes();
        BrowserService::new(&self.profiles, &self.runtime, &self.images)
            .with_tab_discard_minutes(tab_discard_minutes)
    }

    /// Browser service with vault secrets prepared when `profile` runs on a server.
    pub fn browser_for(&self, profile: &Profile) -> BrowserService<'_, FsProfiles, Runtime, FsImages> {
        if !profile.location.is_local() {
            self.prepare_secrets();
        }
        self.browser()
    }

    pub fn machines(
        &self,
    ) -> MachineService<'_, FsProfiles, FsImages, Disks, FsKeys, Runtime, Vault, FsProxyStore> {
        self.machines_with_idle(anclav_app::IdlePolicy::default())
    }

    pub fn machines_with_idle(
        &self,
        idle: anclav_app::IdlePolicy,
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
            idle,
        }
    }

    pub fn proxy_library(&self) -> ProxyLibraryService<'_, FsProxyStore, FsProfiles, Vault> {
        ProxyLibraryService {
            proxies: &self.proxies,
            profiles: &self.profiles,
            vault: &self.vault,
        }
    }

    /// SSH entry tunnel launcher for profiles whose effective entry is an SSH server (ADR 0029).
    /// Running machines' links that reach server `id` (or go through it) go
    /// its new way now; its old way's connections end (ADR 0034). Best effort:
    /// a link that cannot be made anew ends, and its machine reaches nothing.
    pub fn relink_server(&self, id: &anclav_domain::ServerId) {
        let _ = anclav_app::EntryTunnel::relink(&self.entry_tunnel(), id);
    }

    pub fn entry_tunnel(&self) -> SshEntryTunnel<FsServers, Arc<Vault>> {
        let layout = self.layout.clone();
        SshEntryTunnel::new(
            self.remote.clone(),
            self.servers.clone(),
            self.vault.clone(),
            self.layout.runs(),
            move |id| layout.run(id),
        )
    }

    pub fn start_machine(&self, id: &ProfileId, on_battery: bool) -> Result<StartOutcome, AppError> {
        self.boot_machine(id, false, on_battery)
    }

    pub fn restart_machine(&self, id: &ProfileId, on_battery: bool) -> Result<StartOutcome, AppError> {
        self.boot_machine(id, true, on_battery)
    }

    fn boot_machine(
        &self,
        id: &ProfileId,
        restart: bool,
        on_battery: bool,
    ) -> Result<StartOutcome, AppError> {
        // Never the defaults: they have no entry hop (W24-01).
        let settings = self
            .settings
            .load()
            .map_err(|e| AppError::at("read the settings", e))?;
        let local = self
            .profiles
            .load(id)
            .ok()
            .flatten()
            .is_some_and(|p| p.location.is_local());
        let layout = self.layout.clone();
        let hb = move |p: &Profile| crate::host_build::plan_for_profile(&layout, p);
        let svc = self.machines_with_idle(settings.idle.policy_for(local && on_battery));
        let tunnel = self.entry_tunnel();
        let log = anclav_app::LogPolicy {
            keep_days: settings.connection_log_days.max(1),
            file_mib: anclav_store_fs::normalize_log_file_mib(settings.connection_log_file_mib),
        };
        let bundles = self.bundles();
        let ssh_user_data = self.ssh_user_data();
        let apply_user_data = |pid: &ProfileId| bundles.apply_pending_user_data(pid, &ssh_user_data);
        if restart {
            svc.restart_with_user_data(id, &settings.default_entry, &tunnel, Some(&hb), log, &apply_user_data)
        } else {
            svc.start_with_user_data(id, &settings.default_entry, &tunnel, Some(&hb), log, &apply_user_data)
        }
    }

    pub fn image_service(&self) -> ImageService<'_, FsImages, FsProfiles, Runtime> {
        ImageService {
            images: &self.images,
            store: &self.profiles,
            runtime: &self.runtime,
        }
    }

    pub fn endpoints(&self) -> EndpointService<'_, FsProfiles, FsImages, Runtime, Vault> {
        EndpointService {
            store: &self.profiles,
            images: &self.images,
            runtime: &self.runtime,
            vault: &self.vault,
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
        HarnessCacheService {
            cache: &self.harness_cache,
            downloader: &self.harness_downloader,
        }
    }

    pub fn journal(&self) -> JournalService<'_, FsProfiles, Runtime> {
        JournalService {
            store: &self.profiles,
            journal: &self.runtime,
        }
    }

    pub fn review(&self) -> ReviewService<'_, FsProfiles, Runtime, SystemDiff> {
        ReviewService {
            store: &self.profiles,
            runtime: &self.runtime,
            diff: &SystemDiff,
        }
    }

    pub fn providers(&self) -> ProviderService<'_, FsProfiles, Runtime, Vault> {
        ProviderService {
            store: &self.profiles,
            runtime: &self.runtime,
            vault: &self.vault,
        }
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

    pub fn processes(&self) -> anclav_app::ProcessService<'_, Runtime> {
        anclav_app::ProcessService {
            runtime: &self.runtime,
        }
    }

    pub fn files(&self) -> FileService<'_, Runtime, FsHostFiles> {
        FileService {
            runtime: &self.runtime,
            host: &FsHostFiles,
        }
    }

    pub fn servers(&self) -> ServersService<'_, FsProfiles, FsServers, SshRemote, Vault> {
        ServersService {
            profiles: &self.profiles,
            servers: &self.servers,
            remote: &self.remote,
            vault: &self.vault,
        }
    }

    pub fn profile(&self, id: &str) -> Result<Profile, CommandError> {
        Ok(self.profile_service().get(&crate::views::profile_id(id)?)?)
    }

    /// Refuses what other programs would keep and run later (ssh entries, MCP
    /// client configs, the browsers' native host) while the command line's
    /// path is gone when this run ends.
    pub fn ensure_lasting_cli(&self) -> Result<(), CommandError> {
        match self.temporary {
            Some(place) => Err(CommandError::new(Code::ExternalApp).with("why", place.why())),
            None => Ok(()),
        }
    }

    /// Pure SSH login configuration (socket path, options, destination) without
    /// contacting remote servers; safe to run from the watcher or under `SSH_LOCK`.
    pub fn login_config(&self, profile: &Profile) -> Result<Login, CommandError> {
        if !self.cli.exists() {
            return Err(CommandError::new(Code::CliMissing).with("path", self.cli.display()));
        }
        self.ssh
            .login(profile, &self.runtime, &self.keys)
            .map_err(CommandError::failed)
    }

    pub fn login(&self, profile: &Profile) -> Result<Login, CommandError> {
        if !self.cli.exists() {
            return Err(CommandError::new(Code::CliMissing).with("path", self.cli.display()));
        }
        if matches!(profile.location, anclav_domain::Location::Server(_)) {
            self.prepare_secrets();
            // Ensure the server master and forwarded `ssh.sock` are active before ssh starts.
            let _ = self.runtime.status_for(profile);
        }
        self.login_config(profile)
    }

    /// Detaches a local encrypted profile's container if its VMM is stopped,
    /// serialized under the profile lock so it never races a concurrent start.
    pub fn detach_if_stopped(&self, id: &ProfileId) {
        if !self.local_crypt.is_mounted(id) {
            return;
        }
        // A step holding the lock (a start, an encryption) uses the
        // container and locks it again itself: never waited for.
        if let Ok(Some(lock)) = self.profiles.try_lock(id) {
            self.detach_stopped(id, &lock);
        }
    }

    /// Detaches every idle (stopped) mounted local encrypted container on clean shutdown,
    /// skipping profiles currently starting or stopping (`skip`).
    /// Running VMs intentionally survive app restarts and stay mounted. A
    /// profile whose lock someone else holds (the command line starting or
    /// encrypting it) is skipped, not waited for: they use its container, and
    /// the exit must end promptly for an update to take its place.
    pub fn detach_idle_local_containers(&self, skip: impl Fn(&ProfileId) -> bool) {
        let Ok(profiles) = self.profiles.list() else {
            return;
        };
        // Not only encrypted profiles': an encryption cut short leaves its
        // container attached to a profile not marked encrypted yet.
        for p in profiles
            .iter()
            .filter(|p| p.location.is_local() && !skip(&p.id) && self.local_crypt.is_mounted(&p.id))
        {
            if let Ok(Some(lock)) = self.profiles.try_lock(&p.id) {
                self.detach_stopped(&p.id, &lock);
            }
        }
    }

    /// Detaches `id`'s container if its machine is stopped; `_lock` is its profile lock.
    fn detach_stopped(&self, id: &ProfileId, _lock: &anclav_app::ProfileLock) {
        if matches!(self.runtime.local().status(id), Ok(RuntimeStatus::Stopped { .. })) {
            let _ = self.local_crypt.detach(id);
        }
    }

    /// A start needs the signed machine runner; say where it was looked for.
    pub fn check_vmm(&self) -> Result<(), CommandError> {
        if self.vmm.exists() {
            Ok(())
        } else {
            Err(CommandError::new(Code::RunnerMissing).with("path", self.vmm.display()))
        }
    }
}
