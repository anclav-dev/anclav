//! Composition root: wires the file-system, libkrun, remote server and ssh
//! adapters to the use cases.

#[path = "ctx_services.rs"]
mod services;
#[path = "ctx_ssh_config.rs"]
mod ssh_config;

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anclav_app::{ByLocation, EventJournal, LocalCrypt, MachineRuntime, ProfileStore};
use anclav_domain::{ProfileId, ProxyId, ServerId, VaultId};
use anclav_release::HttpHarnessDownloader;
use anclav_remote::{LocalParts, RemoteMachines, SshRemote};
use anclav_runtime_krun::{HostLimits, KrunRuntime};
use anclav_ssh::Ssh;
use anclav_store_fs::{
    AppImageRun, FsBundles, FsDisks, FsEvents, FsFolderStore, FsHarnessCache, FsHostBuildTrustStore,
    FsImages, FsKeys, FsProfiles, FsProxyStore, FsServerAutoStartStore, FsServers, FsSettings, FsSnapshots,
    FsTemplateStore, HdiutilLocalCrypt, Layout, Vault,
};
use anyhow::{Context, Result};

const VMM_BINARY: &str = "anclav-vmm";

/// Machines here or on a server, by the profile's location (ADR 0019).
pub type Runtime = ByLocation<KrunRuntime, Servers, FsProfiles>;
pub type Disks = ByLocation<FsDisks, Servers, FsProfiles>;
/// Machines on the person's servers, over their connections.
pub type Servers = RemoteMachines<FsProfiles, FsServers, Arc<Vault>>;

#[derive(Debug)]
pub struct Ctx {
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
    pub servers: FsServers,
    pub remote: Arc<SshRemote>,
    pub parts: LocalParts,
    pub host: HostLimits,
    pub vault: Arc<Vault>,
    pub proxies: FsProxyStore,
    pub host_build_trust: FsHostBuildTrustStore,
    pub server_autostart: FsServerAutoStartStore,
    pub settings: FsSettings,
    pub events: EventJournal<FsEvents>,
    pub ssh: Ssh,
    pub layout: Layout,
    vmm: PathBuf,
    secrets_ready: Cell<bool>,
    /// This binary's only path is gone when the run ends (an `AppImage`'s mount
    /// with no launcher that stays): nothing that outlives the run may name it.
    pub(crate) cli_temporary: bool,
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

/// Where the server parts live: the macOS bundle's `Contents/Resources/server-parts`,
/// a Linux package's `share/anclav/server-parts` (`AppImage` `$APPDIR/usr/share/anclav`
/// or `.deb` `/usr/share/anclav`), else (a development build) `build/remote` of the
/// checkout.
fn parts_dir(exe: &Path) -> Option<PathBuf> {
    let (p2, p3) = (exe.ancestors().nth(2), exe.ancestors().nth(3));
    let checkout = cfg!(debug_assertions).then(|| p3.map(|r| r.join("build/remote"))).flatten();
    [
        p2.map(|p| p.join("Resources/server-parts")),
        p2.map(|p| p.join("share/anclav/server-parts")),
        p3.map(|p| p.join("share/anclav/server-parts")),
        checkout,
    ]
    .into_iter()
    .flatten()
    .find(|dir| dir.join(anclav_remote::MANIFEST).is_file())
}

/// Resolves the running binary's canonical path so symlinked installs
/// (such as `/opt/homebrew/bin/anclav -> /Applications/anclav.app/Contents/MacOS/anclav`)
/// locate sibling `anclav-vmm`, `Contents/Resources/server-parts`, and `anclav.app`.
pub(crate) fn canonical_exe(exe: PathBuf) -> PathBuf {
    std::fs::canonicalize(&exe).unwrap_or(exe)
}

/// Validates `ANCLAV_WIN_HOME_WSL`: must be an existing directory under
/// `/mnt/<single-ascii-letter>/...` with no NUL bytes or `..` traversal.
fn resolve_win_home_wsl_with(raw: Option<std::ffi::OsString>, is_dir: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    use std::path::Component;
    let path = PathBuf::from(raw.filter(|v| !v.is_empty())?);
    if !path.is_absolute()
        || path.as_os_str().to_string_lossy().contains('\0')
        || path.components().any(|c| matches!(c, Component::ParentDir))
    {
        return None;
    }
    let mut c = path.components();
    let ok = matches!(c.next(), Some(Component::RootDir))
        && matches!(c.next(), Some(Component::Normal(s)) if s == "mnt")
        && matches!(c.next(), Some(Component::Normal(d)) if d.to_str().is_some_and(|s| s.len() == 1 && s.as_bytes()[0].is_ascii_alphabetic()))
        && c.next().is_some();
    (ok && is_dir(&path)).then_some(path)
}

/// `anclav-vmm` next to this binary; in a test build `ANCLAV_VMM` may name
/// another (a build for people has no such switch).
fn vmm_path_for(exe: &Path) -> PathBuf {
    #[cfg(any(debug_assertions, feature = "test-hooks"))]
    if let Some(p) = std::env::var_os("ANCLAV_VMM") {
        eprintln!("WARNING: ANCLAV_VMM runs {} as the VMM (test builds only)", p.to_string_lossy());
        return PathBuf::from(p);
    }
    exe.with_file_name(VMM_BINARY)
}

fn open_vault(layout: &Layout) -> Result<Vault> {
    let (vault, warning) = Vault::from_env(layout).context("open the vault")?;
    if let Some(w) = warning {
        eprintln!("{w}");
    }
    Ok(vault)
}

impl Ctx {
    pub fn new() -> Result<Self> {
        let layout = Layout::from_env();
        let vault = open_vault(&layout)?;
        if let Err(e) = anclav_store_fs::exclude_from_backups(&layout) {
            eprintln!("warning: could not keep the images and disks out of backups: {e}");
        }
        // ssh runs this binary again as its ProxyCommand (`anclav proxy <socket>`),
        // by a path that outlives this run (an AppImage's mount does not).
        let exe = canonical_exe(std::env::current_exe().context("locate this binary")?);
        let vmm = vmm_path_for(&exe);
        let cli = anclav_store_fs::stable_cli(&layout, &exe, &AppImageRun::from_env());
        let mut ctx = Self::from_parts(layout, vault, vmm, &exe, cli.path().to_path_buf());
        ctx.cli_temporary = cli.temporary().is_some();
        // SSH exits kept from before an exit named its server learn it, once
        // (ADR 0034); a start finds an unnamed one by itself too.
        if let Err(e) = anclav_store_fs::run_once(&ctx.layout, anclav_app::SSH_EXIT_SERVERS_CHANGE, || {
            ctx.servers_service().link_ssh_exits().map(|_| ())
        }) {
            eprintln!("warning: could not link SSH exits to their servers: {e}");
        }
        Ok(ctx)
    }

    /// Read-only context for `anclav uninstall`: skips backup exclusions, `server-owner`
    /// creation, `vault-scope` / `vault-scope.origin` writes, launcher writes, and migrations.
    pub fn new_readonly(layout: Layout) -> Result<Self> {
        let vault = Vault::from_env_readonly(&layout).context("open the vault")?;
        let exe = canonical_exe(std::env::current_exe().context("locate this binary")?);
        let vmm = vmm_path_for(&exe);
        Ok(Self::build_parts(layout, vault, vmm, &exe, exe.clone(), true))
    }

    /// `exe` is this binary (its parts beside it); `cli` the path other programs
    /// run it by later.
    pub(crate) fn from_parts(layout: Layout, vault: Vault, vmm: PathBuf, exe: &Path, cli: PathBuf) -> Self {
        Self::build_parts(layout, vault, vmm, exe, cli, false)
    }

    fn build_parts(
        layout: Layout, vault: Vault, vmm: PathBuf, exe: &Path, cli: PathBuf, readonly: bool,
    ) -> Self {
        let homes = layout.clone();
        let servers = FsServers::new(layout.clone());
        let (pinned, tor_state) = (servers.clone(), servers.clone());
        let local_crypt = Arc::new(HdiutilLocalCrypt::new(layout.clone()));
        let local = local_runtime(vmm.clone(), &layout, Arc::clone(&local_crypt));
        let person = resolve_win_home_wsl_with(std::env::var_os("ANCLAV_WIN_HOME_WSL"), Path::is_dir)
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .unwrap_or_default();
        let srv_scope = layout.runs().join("srv");
        // Short `/tmp/anclav-<uid>-<hash>` dir keeps macOS `ControlPath` + 17-char
        // OpenSSH temp suffix under the 104-byte `sun_path` limit for any username.
        let srv_run = if readonly { srv_scope.clone() } else { anclav_remote::short_run_dir(&srv_scope).unwrap_or_else(|_| srv_scope.clone()) };
        let vault = Arc::new(vault);
        let remote = Arc::new(
            SshRemote::new(cli.clone(), srv_run.clone(), person, move |id| pinned.known_hosts(id))
                .with_tor_state(move |id| tor_state.tor_state(id))
                .with_servers(servers.clone(), Arc::clone(&vault)),
        );
        let profiles = FsProfiles::new(layout.clone());
        let on_servers = RemoteMachines::new(
            Arc::clone(&remote), profiles.clone(), servers.clone(), Arc::clone(&vault), srv_run, local.guest_protocol(),
        )
        .with_state_root(srv_scope)
        .with_parts(LocalParts::new(parts_dir(exe)));
        let on_servers = if readonly { on_servers } else { with_owner(on_servers, &layout) };
        let parts = LocalParts::new(parts_dir(exe));
        Self {
            profiles: profiles.clone(),
            bundles: FsBundles::new(layout.clone()),
            folders: FsFolderStore::new(layout.clone()),
            templates: FsTemplateStore::new(layout.clone()),
            images: FsImages::new(layout.clone()),
            harness_cache: FsHarnessCache::new(layout.harness_cache()),
            harness_downloader: HttpHarnessDownloader::new(),
            disks: ByLocation::new(FsDisks::new(layout.clone()), on_servers.clone(), profiles.clone()),
            snapshots: FsSnapshots::new(layout.clone()),
            local_crypt,
            keys: FsKeys::new(layout.clone()),
            runtime: ByLocation::new(local, on_servers, profiles),
            servers,
            remote,
            parts,
            host: HostLimits::new(layout.home()),
            vault,
            proxies: FsProxyStore::new(layout.clone()),
            host_build_trust: FsHostBuildTrustStore::new(layout.clone()),
            server_autostart: FsServerAutoStartStore::new(layout.clone()),
            settings: FsSettings::new(layout.clone()),
            events: EventJournal::new(FsEvents::new(layout.clone())),
            ssh: Ssh::new(cli, move |id| homes.known_hosts(id)),
            layout,
            vmm,
            secrets_ready: Cell::new(false),
            cli_temporary: false,
        }
    }

    pub fn vmm_path(&self) -> &Path {
        &self.vmm
    }

    /// Moves what earlier versions kept of the exits' secrets (profile files, an
    /// item per profile id, spec files) where it belongs now; for the commands that
    /// need secrets, once. A profile that cannot be moved is reported, not fatal.
    pub fn prepare_secrets(&self) {
        if self.secrets_ready.replace(true) {
            return;
        }
        if let Err(e) = crate::secrets::unlock_in_use(self) {
            eprintln!("warning: {e:#}");
        }
        self.finish_prepare_secrets();
    }

    /// Non-interactive variant for `ProxyCommand` and MCP where `stdin`/`stdout`
    /// carry protocol frames and must never be prompted or read.
    pub fn prepare_secrets_noninteractive(&self) -> Result<()> {
        if self.secrets_ready.replace(true) {
            return Ok(());
        }
        if let Err(e) = crate::secrets::check_unlocked_noninteractive(self) {
            self.secrets_ready.set(false);
            return Err(e);
        }
        self.finish_prepare_secrets();
        Ok(())
    }

    /// Interactive CLI helper: unlocks/prepares vault secrets when `profile`
    /// runs on a remote server (no-op for local profiles so local operations
    /// never prompt unnecessarily).
    pub fn prepare_secrets_for_profile(&self, profile: &anclav_domain::Profile) {
        if !profile.location.is_local() {
            self.prepare_secrets();
        }
    }

    /// Loads `id` and prepares secrets interactively if it is a remote profile.
    pub fn prepare_secrets_for_profile_id(&self, id: &ProfileId) {
        if let Ok(Some(profile)) = self.profiles.load(id) {
            self.prepare_secrets_for_profile(&profile);
        }
    }

    /// Non-interactive MCP helper: prepares vault secrets when `profile` runs
    /// on a remote server, failing cleanly if locked.
    pub fn prepare_secrets_for_profile_noninteractive(&self, profile: &anclav_domain::Profile) -> Result<()> {
        if !profile.location.is_local() {
            self.prepare_secrets_noninteractive()?;
        }
        Ok(())
    }

    /// Loads `id` and prepares secrets non-interactively if it is a remote profile.
    pub fn prepare_secrets_for_profile_id_noninteractive(&self, id: &ProfileId) -> Result<()> {
        if let Ok(Some(profile)) = self.profiles.load(id) {
            self.prepare_secrets_for_profile_noninteractive(&profile)?;
        }
        Ok(())
    }

    /// Snapshots a profile's current SSH exit with its vault secrets so its
    /// saved-server tunnel key can be retired after an exit change or delete.
    /// Returns `None` when the exit is not SSH or its secrets cannot be read.
    pub(crate) fn snapshot_ssh_exit(&self, id: &ProfileId) -> Option<anclav_domain::Exit> {
        let profile = self.profiles.load(id).ok().flatten()?;
        if !matches!(profile.exit, anclav_domain::PublicExit::Ssh(_)) {
            return None;
        }
        self.profile_service().exit_with(&profile, &self.proxies).ok()
    }

    fn finish_prepare_secrets(&self) {
        let moved = anclav_store_fs::prepare_secrets(&self.layout, &self.vault);
        for w in &moved.warnings {
            eprintln!("warning: {w}");
        }
        let specs = anclav_runtime_krun::remove_secret_specs(&self.layout.runs());
        if let Some(w) = anclav_store_fs::secrets_were_on_disk(moved.from_files, specs) {
            eprintln!("{w}");
        }
    }

    /// Gives this data directory secret store items of its own, copying `keys`,
    /// `server_ids`, and `proxy_ids` secrets to the new scope.
    pub fn new_scope(&self, keys: &[VaultId], server_ids: &[ServerId], proxy_ids: &[ProxyId]) -> Result<()> {
        self.vault
            .new_scope(&self.layout, keys, server_ids, proxy_ids)
            .map_err(anyhow::Error::from_boxed)
    }

    #[cfg(test)]
    pub(crate) fn secrets_prepared(&self) -> bool {
        self.secrets_ready.get()
    }

    #[cfg(test)]
    pub(crate) fn for_tests(dir: &Path) -> Self {
        let layout = Layout::new(dir);
        let vault = Vault::for_tests(&layout, anclav_store_fs::ProgramDirs::only(Vec::new()));
        let vmm = dir.join(VMM_BINARY);
        let cli = dir.join("anclav");
        let _ = std::fs::write(&cli, "");
        let exe = cli.clone();
        Self::from_parts(layout, vault, vmm, &exe, cli)
    }
}

/// Names this install to the servers (ADR 0019). A secret that cannot be read
/// sends nothing to any server and says why, never "no owner".
fn with_owner<P, S, K>(machines: RemoteMachines<P, S, K>, layout: &Layout) -> RemoteMachines<P, S, K> {
    match anclav_store_fs::server_owner_secret(layout.home()) {
        Ok(secret) => machines.with_owner(secret),
        Err(e) => machines.with_owner_unreadable(&e.to_string()),
    }
}

#[cfg(test)]
#[path = "ctx_tests.rs"]
mod tests;

#[cfg(test)]
mod win_home_tests {
    use super::*;

    #[test]
    fn resolve_win_home_wsl_accepts_only_valid_mnt_drive_dirs() {
        let ok = |s: &str| resolve_win_home_wsl_with(Some(s.into()), |_| true);
        assert_eq!(ok("/mnt/c/Users/dev"), Some(PathBuf::from("/mnt/c/Users/dev")));
        assert_eq!(resolve_win_home_wsl_with(Some("/mnt/c/Users/dev".into()), |_| false), None);
        assert_eq!(resolve_win_home_wsl_with(None, |_| true), None);
        for bad in [
            "", "mnt/c/Users/dev", "/mnt/c", "/mnt/c/.", "/mnt/cc/Users/dev",
            "/mnt/1/Users/dev", "/home/anclav", "/mnt/c/Users/../etc", "/mnt/c/Users/a\0b",
        ] {
            assert_eq!(ok(bad), None, "{bad:?}");
        }
    }
}
