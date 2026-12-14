//! Composition root: the same adapters the command line wires (`crates/cli`), for the
//! app. Shared by every command through Tauri's state, and by the threads that
//! start and stop machines, so everything in it is `Send + Sync`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Once};

use anclav_app::{ByLocation, EventJournal, LocalCrypt, MachineRuntime, ProfileStore};
use anclav_domain::ProfileId;
use anclav_release::HttpHarnessDownloader;
use anclav_remote::{LocalParts, RemoteMachines, SshRemote};
use anclav_runtime_krun::{HostLimits, KrunRuntime, RunLogs};
use anclav_ssh::Ssh;
use anclav_store_fs::{
    FsBundles, FsDisks, FsEvents, FsFolderStore, FsHarnessCache, FsHostBuildTrustStore, FsImages, FsKeys,
    FsProfiles, FsProxyStore, FsServerAutoStartStore, FsServers, FsSettings, FsSnapshots, FsTemplateStore,
    HdiutilLocalCrypt, Layout, Vault,
};

/// The two programs the app runs. In the app bundle both sit next to it in
/// `Contents/MacOS`; `cargo xtask build` puts signed ones in `target/release`.
const VMM: (&str, &str) = ("anclav-vmm", "ANCLAV_VMM");
/// The command line, run by ssh as its `ProxyCommand`.
const CLI: (&str, &str) = ("anclav", "ANCLAV_CLI");

/// Where a program is: next to the app, else (a development build run from
/// `target/debug`) the signed release build beside it. Test builds may name another
/// with its variable.
fn locate((name, env): (&str, &str), exe: &Path) -> PathBuf {
    #[cfg(not(any(debug_assertions, feature = "test-hooks")))]
    let _ = env;
    // A build for people has no such switch.
    #[cfg(any(debug_assertions, feature = "test-hooks"))]
    if let Some(p) = std::env::var_os(env) {
        eprintln!("WARNING: {env} runs {} (test builds only)", p.to_string_lossy());
        return PathBuf::from(p);
    }
    let beside = exe.with_file_name(name);
    if beside.exists() || !cfg!(debug_assertions) {
        return beside;
    }
    exe.parent()
        .and_then(Path::parent)
        .map(|target| target.join("release").join(name))
        .filter(|p| p.exists())
        .unwrap_or(beside)
}

/// Returns `true` when `path` lies inside macOS Gatekeeper's read-only
/// `/AppTranslocation/` mount (e.g. launched directly from Downloads/DMG).
#[must_use]
pub fn is_app_translocated(path: &Path) -> bool {
    path.to_string_lossy().contains("/AppTranslocation/")
}

/// Machines here or on a server, by the profile's location (ADR 0019).
pub type Runtime = ByLocation<KrunRuntime, Servers, FsProfiles>;
pub type Disks = ByLocation<FsDisks, Servers, FsProfiles>;
/// Machines on the person's servers, over their connections.
pub type Servers = RemoteMachines<FsProfiles, FsServers, Arc<Vault>>;

pub struct Core {
    pub layout: Layout,
    pub profiles: FsProfiles,
    pub bundles: FsBundles,
    pub folders: FsFolderStore,
    pub templates: FsTemplateStore,
    pub images: FsImages,
    pub harness_cache: FsHarnessCache,
    pub harness_downloader: HttpHarnessDownloader,
    pub disks: Disks,
    pub snapshots: FsSnapshots,
    pub local_crypt: Arc<HdiutilLocalCrypt>,
    pub keys: FsKeys,
    pub runtime: Runtime,
    pub proxies: FsProxyStore,
    pub host_build_trust: FsHostBuildTrustStore,
    pub server_autostart: FsServerAutoStartStore,
    pub servers: FsServers,
    pub remote: Arc<SshRemote>,
    /// The remote parts this app carries for servers (ADR 0019).
    pub parts: LocalParts,
    pub host: HostLimits,
    pub vault: Arc<Vault>,
    pub settings: FsSettings,
    /// The profiles' machine events (ADR 0026); it remembers what it last saw.
    pub events: EventJournal<FsEvents>,
    pub logs: RunLogs,
    pub ssh: Ssh,
    pub vmm: PathBuf,
    pub cli: PathBuf,
    /// `true` when running from an ephemeral macOS `/AppTranslocation/` path.
    pub app_translocated: bool,
    secrets_ready: Once,
}

impl std::fmt::Debug for Core {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Core")
            .field("home", &self.layout.home())
            .finish_non_exhaustive()
    }
}

impl Core {
    /// `ANCLAV_HOME`, else the usual data directory; the exits' secrets where the
    /// CLI keeps them.
    pub fn from_env() -> std::io::Result<Self> {
        let exe = std::env::current_exe()?;
        let layout = Layout::from_env();
        let (vault, warning) = Vault::from_env(&layout)?;
        if let Some(w) = warning {
            eprintln!("anclav: {w}");
        }
        if let Err(e) = anclav_store_fs::exclude_from_backups(&layout) {
            eprintln!("anclav: could not keep the images and disks out of backups: {e}");
        }
        let mut core = Self::new(layout, vault, locate(VMM, &exe), locate(CLI, &exe));
        core.app_translocated |= is_app_translocated(&exe);
        Ok(core)
    }

    pub fn new(layout: Layout, vault: Vault, vmm: PathBuf, cli: PathBuf) -> Self {
        let logs = layout.clone();
        let homes = layout.clone();
        let servers = FsServers::new(layout.clone());
        let pinned = servers.clone();
        let local_crypt = Arc::new(HdiutilLocalCrypt::new(layout.clone()));
        let local = local_runtime(vmm.clone(), &layout, Arc::clone(&local_crypt));
        let person = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let srv_scope = layout.runs().join("srv");
        // Short `/tmp/anclav-<uid>-<hash>` dir keeps macOS `ControlPath` + 17-char
        // OpenSSH temp suffix under the 104-byte `sun_path` limit for any username.
        let srv_run = anclav_remote::short_run_dir(&srv_scope).unwrap_or_else(|_| srv_scope.clone());
        let remote = Arc::new(SshRemote::new(cli.clone(), srv_run.clone(), person, move |id| {
            pinned.known_hosts(id)
        }));
        let vault = Arc::new(vault);
        let on_servers = RemoteMachines::new(
            remote.clone(),
            FsProfiles::new(layout.clone()),
            servers.clone(),
            vault.clone(),
            srv_run,
            local.guest_protocol(),
        )
        .with_sync_supervisor(srv_scope, anclav_runtime_krun::host_markers());
        Self {
            vault,
            profiles: FsProfiles::new(layout.clone()),
            bundles: FsBundles::new(layout.clone()),
            folders: FsFolderStore::new(layout.clone()),
            templates: FsTemplateStore::new(layout.clone()),
            images: FsImages::new(layout.clone()),
            harness_cache: FsHarnessCache::new(layout.harness_cache()),
            harness_downloader: HttpHarnessDownloader::new(),
            disks: ByLocation::new(
                FsDisks::new(layout.clone()),
                on_servers.clone(),
                FsProfiles::new(layout.clone()),
            ),
            snapshots: FsSnapshots::new(layout.clone()),
            local_crypt,
            keys: FsKeys::new(layout.clone()),
            runtime: ByLocation::new(local, on_servers, FsProfiles::new(layout.clone())),
            proxies: FsProxyStore::new(layout.clone()),
            host_build_trust: FsHostBuildTrustStore::new(layout.clone()),
            server_autostart: FsServerAutoStartStore::new(layout.clone()),
            remote,
            servers,
            parts: LocalParts::new(crate::servers::parts_dir()),
            host: HostLimits::new(layout.home()),
            settings: FsSettings::new(layout.clone()),
            events: EventJournal::new(FsEvents::new(layout.clone())),
            logs: RunLogs::new(layout.runs(), move |id| logs.run(id)),
            ssh: Ssh::new(cli.clone(), move |id| homes.known_hosts(id)),
            app_translocated: is_app_translocated(&cli) || is_app_translocated(&vmm),
            layout,
            vmm,
            cli,
            secrets_ready: Once::new(),
        }
    }

    /// Moves what earlier versions kept of the exits' secrets where it belongs now,
    /// once, before the first command that needs secrets (as the CLI does). A
    /// profile that cannot be moved is reported, never fatal.
    pub fn prepare_secrets(&self) {
        self.secrets_ready.call_once(|| {
            let moved = anclav_store_fs::prepare_secrets(&self.layout, &self.vault);
            for w in &moved.warnings {
                eprintln!("anclav: {w}");
            }
            let specs = anclav_runtime_krun::remove_secret_specs(&self.layout.runs());
            if let Some(w) = anclav_store_fs::secrets_were_on_disk(moved.from_files, specs) {
                eprintln!("anclav: {w}");
            }
        });
    }
}

/// Builds the local `KrunRuntime` with an exit hook that locks a stopped
/// encrypted local container once its VMM exits.
fn local_runtime(vmm: PathBuf, layout: &Layout, crypt: Arc<HdiutilLocalCrypt>) -> KrunRuntime {
    let runs = layout.clone();
    let profiles = FsProfiles::new(layout.clone());
    let run_check = layout.clone();
    KrunRuntime::new(vmm, move |id| runs.run(id)).with_on_exit(move |id: &ProfileId| {
        if let Ok(Some(profile)) = profiles.load(id)
            && profile.location.is_local()
            && profile.encrypted
            && crypt.is_mounted(id)
        {
            let Ok(_lock) = profiles.lock(id) else {
                return;
            };
            let lock_file = run_check.run(id).join(anclav_vmm_protocol::LOCK_FILE);
            if !anclav_vmm_protocol::lock::is_held(&lock_file).unwrap_or(true) {
                let _ = crypt.detach(id);
            }
        }
    })
}

#[path = "core_services.rs"]
mod services;

#[cfg(test)]
#[path = "core_tests.rs"]
mod tests;
