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
use anclav_ssh::Login;
use anclav_store_fs::{
    FsBundles, FsFolderStore, FsHarnessCache, FsHostFiles, FsImages, FsKeys, FsProfiles, FsProxyStore,
    FsServers, FsSnapshots, FsTemplateStore, HdiutilLocalCrypt, Settings, SystemDiff, Vault,
};

use crate::error::{Code, CommandError};

use super::{Core, Disks, Runtime};

impl Core {
    pub fn settings(&self) -> Result<Settings, CommandError> {
        self.settings.load().map_err(CommandError::failed)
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
    pub fn entry_tunnel(&self) -> SshEntryTunnel<FsServers, Arc<Vault>> {
        let layout = self.layout.clone();
        SshEntryTunnel::new(
            self.remote.clone(),
            self.servers.clone(),
            self.vault.clone(),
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
        let settings = self.settings.load().unwrap_or_default();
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
        if restart {
            svc.restart_with_host_build(id, &settings.default_entry, &tunnel, Some(&hb))
        } else {
            svc.start_with_host_build(id, &settings.default_entry, &tunnel, Some(&hb))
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

    pub fn reach(&self) -> ReachService<'_, FsProfiles, Vault, ThroughExit, FsProxyStore> {
        ReachService {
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
        let Ok(_lock) = self.profiles.lock(id) else {
            return;
        };
        if matches!(self.runtime.local().status(id), Ok(RuntimeStatus::Stopped { .. })) {
            let _ = self.local_crypt.detach(id);
        }
    }

    /// Detaches every idle (stopped) mounted local encrypted container on clean shutdown,
    /// skipping profiles currently starting or stopping (`skip`).
    /// Running VMs intentionally survive app restarts and stay mounted.
    pub fn detach_idle_local_containers(&self, skip: impl Fn(&ProfileId) -> bool) {
        let Ok(profiles) = self.profiles.list() else {
            return;
        };
        for p in profiles.iter().filter(|p| {
            p.location.is_local() && p.encrypted && !skip(&p.id) && self.local_crypt.is_mounted(&p.id)
        }) {
            self.detach_if_stopped(&p.id);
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
