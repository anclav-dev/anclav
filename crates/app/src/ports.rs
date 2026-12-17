//! Ports: what the use cases need from the outside world, as traits.

use crate::browser::BrowserRequest;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anclav_domain::{
    AddonAnswer, AddonAsk, BrowserTabs, DataAnswer, DataAsk, DataRefusal, Endpoint, EnvVar, ExitAddress,
    ExitPin, FileAnswer, FileAsk, FileRefusal, FontSystem, GuestVersion, HarnessPermissions,
    HarnessStageAnswer, HarnessStageAsk, IdleReason, Install, ModelId, ModelsAsk, PlainName, Profile,
    ProfileId, ProfileSecrets, SecretVar, SyncReport, VaultId,
};

use crate::boot::{BootPlan, IdlePolicy, ProjectPlan};
use crate::error::AdapterError;
pub use crate::image_ports::{BaseImage, ImageCatalog, KeptImages, StoredImage};

pub type PortResult<T> = Result<T, AdapterError>;

#[path = "ports_guest.rs"]
mod guest;
pub use guest::{HarnessAccounts, MachineProcesses, ProcessFeed};
#[path = "ports_connections.rs"]
mod connections;
pub use connections::{ActivityLog, Blocked, Connection, ConnectionLog, ConnectionOutcome, NotOut, Refuser};
#[path = "ports_crypt.rs"]
mod crypt;
pub use crypt::{LocalCrypt, NoopLocalCrypt, RECORDS_IN_CONTAINER};
#[path = "ports_files.rs"]
mod files;
pub use files::{HostFile, HostFiles};
#[path = "ports_host.rs"]
mod host;
pub use host::{ExitReachability, HostFacts, HostInfo, HostValue};
#[path = "ports_proxies.rs"]
mod proxies;
pub use proxies::{
    BulkImportItem, BulkImportReport, NoProxies, ProxyBatchCheck, ProxyLock, ProxyStore, ProxyVault,
    SaveProxyInput,
};
#[path = "ports_lock.rs"]
mod lock;
pub use lock::ProfileLock;
#[path = "ports_servers.rs"]
mod servers;
#[path = "ports_snapshots.rs"]
mod snapshots;
#[path = "ports_status.rs"]
mod status;
pub use crate::ports_fonts::FontDisk;
pub use crate::ports_harness_cache::{
    CachedArtifact, HarnessCache, HarnessCacheCleared, HarnessDownloadError, HarnessDownloader,
    NoHarnessCache,
};
pub use servers::{
    HostKey, LocalPart, NewKey, OnceLogin, OwnKeyInfo, Ran, RemoteHost, ServerParts, ServerStore,
    ServerVault, Unreached,
};
pub use snapshots::SnapshotStore;
pub use status::{ExitState, MachinePhase, MachineReach, ProjectSync, RuntimeStatus};
#[path = "ports_state.rs"]
mod state;
pub use state::MachineState;

/// A profile folder whose `profile.json` cannot be read (a newer version wrote it,
/// or it broke): shown, never changed or removed on its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadableProfile {
    pub folder: String,
    pub reason: String,
}

pub trait ProfileStore {
    /// The profiles that can be read (see [`ProfileStore::unreadable`] for the rest).
    fn list(&self) -> PortResult<Vec<Profile>>;
    /// Profile folders whose profile cannot be read.
    fn unreadable(&self) -> PortResult<Vec<UnreadableProfile>>;
    fn load(&self, id: &ProfileId) -> PortResult<Option<Profile>>;
    fn save(&self, profile: &Profile) -> PortResult<()>;
    /// Saves a new profile in a place of its own, made only if no profile has
    /// its id (one made by another thread or process at this moment included);
    /// false, and nothing written, when the id is taken.
    fn create(&self, profile: &Profile) -> PortResult<bool>;
    /// Waits for, then holds, the right to change profile `id`: every thread and
    /// process that changes it takes turns, so none loads it before another's
    /// change is saved and writes over that change. Use cases change a profile
    /// only through `stored::update`, which holds it. Deleting the profile under
    /// its lock keeps the others waiting until it is gone; it never removes the
    /// lock they wait for. `save`, `set_state` and `set_harness_permissions` are
    /// called under it only (the store checks the data's format there).
    fn lock(&self, id: &ProfileId) -> PortResult<ProfileLock>;
    /// Holds profile `id`'s lock ([`ProfileStore::lock`]) when no one holds it,
    /// without waiting; `None` while someone does (a start, an encryption or a
    /// clone may hold it for minutes).
    fn try_lock(&self, id: &ProfileId) -> PortResult<Option<ProfileLock>>;
    /// Waits for, then holds, the right to start profile `id`'s machine: one start
    /// or restart at a time across threads and processes, boot included. Apart
    /// from [`ProfileStore::lock`], so a long boot never holds up profile edits;
    /// always taken before that lock, never while it is held.
    fn machine_lock(&self, id: &ProfileId) -> PortResult<ProfileLock>;
    /// Holds the lease of disposable profile `id` when no one holds it, without
    /// waiting; `None` while its session holds it. The session that made the
    /// profile holds it to the end; a session that died let it go with its process.
    fn try_lease(&self, id: &ProfileId) -> PortResult<Option<ProfileLock>>;
    /// Waits for, then holds, the right to check and make a claim a profile
    /// makes on something profiles share (a host folder bound as a project, a
    /// Direct VPS server), so of two claims made at once by two threads or
    /// processes only one sees the thing free. Taken before a profile's lock,
    /// never while one is held.
    fn claims_lock(&self) -> PortResult<ProfileLock>;
    /// Marks profile `id` as made but not whole yet (a clone whose disk is
    /// still being copied), or no longer: a mark a crash left behind names a
    /// profile to remove (see `ProfileService::recover_interrupted`). A store
    /// whose writes cannot be cut short (in memory) keeps no marks.
    fn set_unfinished(&self, _id: &ProfileId, _unfinished: bool) -> PortResult<()> {
        Ok(())
    }
    /// The profiles marked unfinished (see [`ProfileStore::set_unfinished`]).
    fn unfinished(&self) -> PortResult<Vec<ProfileId>> {
        Ok(Vec::new())
    }
    fn delete(&self, id: &ProfileId) -> PortResult<()>;
    fn state(&self, id: &ProfileId) -> PortResult<MachineState>;
    fn set_state(&self, id: &ProfileId, state: &MachineState) -> PortResult<()>;
    /// Per-harness permission modes kept beside `profile.json` (`Ask` when absent).
    fn harness_permissions(&self, id: &ProfileId) -> PortResult<HarnessPermissions> {
        let _ = id;
        Ok(HarnessPermissions::default())
    }
    /// Saves per-harness permission modes beside `profile.json`.
    fn set_harness_permissions(&self, id: &ProfileId, permissions: &HarnessPermissions) -> PortResult<()> {
        let _ = (id, permissions);
        Ok(())
    }
}

/// Where a profile's secrets (its exit's password or keys, its providers' API keys)
/// are kept, apart from the profile: in the system's secret store, not in a file.
/// Items are named by the profile's [`VaultId`], never by its id, so two data
/// directories with a profile of the same name never share one.
pub trait SecretVault {
    /// The secrets kept under `key`; empty when there are none.
    fn get(&self, key: &VaultId) -> PortResult<ProfileSecrets>;
    /// Keeps `secrets` in place of what was kept; empty secrets remove it.
    fn set(&self, key: &VaultId, secrets: &ProfileSecrets) -> PortResult<()>;
    /// Every key this data directory keeps secrets under.
    fn keys(&self) -> PortResult<Vec<VaultId>>;
}

/// Shows how a file on this computer differs from a text (the machine's version
/// of it).
pub trait TextDiff {
    /// The unified diff of the file at `here` (none yet: empty) against `text`,
    /// both labelled with `path`; empty when they are the same.
    fn unified(&self, here: &Path, path: &str, text: &str) -> PortResult<String>;
}

pub trait MachineDisks {
    /// Makes the disk from the image if it does not exist, and grows it to `size_mib`.
    fn ensure(&self, id: &ProfileId, image: &BaseImage, size_mib: u32) -> PortResult<PathBuf>;
    /// Makes or grows the disk inside a mounted encrypted container directory (`<mnt>/data.img`).
    fn ensure_in(&self, mount_dir: &Path, image: &BaseImage, size_mib: u32) -> PortResult<PathBuf> {
        let _ = (mount_dir, image, size_mib);
        Err("encrypted local disks are not supported by this disk store".into())
    }
    /// Sparsely copies an existing unencrypted local disk (`disk.raw`) into `mount_dir/data.img`
    /// with mode `0o600`. Returns `Ok(true)` if `disk.raw` existed and was copied, or `Ok(false)`
    /// if the profile has no `disk.raw` yet.
    fn copy_to_encrypted_dir(&self, id: &ProfileId, mount_dir: &Path) -> PortResult<bool> {
        let _ = (id, mount_dir);
        Err("encrypted disk migration is not supported by this disk store".into())
    }
    /// Removes an unencrypted local disk (`disk.raw`) after encryption commits (ignoring
    /// `NotFound` and rejecting symlinks).
    fn remove_unencrypted_disk(&self, id: &ProfileId) -> PortResult<()> {
        let _ = id;
        Ok(())
    }
    /// Clones an unencrypted local disk (`src/disk.raw` → `dst/disk.raw`, `0o600`,
    /// APFS `CoW` when on the same volume, Time Machine excluded). Returns `Ok(true)` if
    /// `src` had a disk to clone, or `Ok(false)` if `src` has not been booted yet.
    fn clone_disk(&self, src: &ProfileId, dst: &ProfileId) -> PortResult<bool> {
        let _ = (src, dst);
        Err("local disk cloning is not supported by this disk store".into())
    }
    /// Sparsely copies `src_mount_dir/data.img` into `dst_mount_dir/data.img` (`0o600`)
    /// for cloning an encrypted local profile into a fresh container with an independent key.
    /// Returns `Ok(true)` if `data.img` existed and was copied, or `Ok(false)` if absent.
    fn copy_encrypted_disk(
        &self,
        src_mount_dir: &Path,
        dst_id: &ProfileId,
        dst_mount_dir: &Path,
    ) -> PortResult<bool> {
        let _ = (src_mount_dir, dst_id, dst_mount_dir);
        Err("encrypted disk cloning is not supported by this disk store".into())
    }
    /// The UUID of the root filesystem as it is on the disk now; `None` if unreadable.
    fn root_fs_uuid(&self, id: &ProfileId) -> PortResult<Option<String>>;
    /// The UUID of the root filesystem on a specific disk file (such as `<mnt>/data.img`).
    fn root_fs_uuid_at(&self, disk: &Path) -> PortResult<Option<String>> {
        let _ = disk;
        Ok(None)
    }
    /// What the disk really takes on this computer (its allocated size, not
    /// its nominal one); `None` before it was made.
    fn used_bytes(&self, id: &ProfileId) -> PortResult<Option<u64>>;
    fn delete(&self, id: &ProfileId) -> PortResult<()>;
    /// The font disk of `system`; `None` before its fonts were taken.
    fn fonts(&self, system: FontSystem) -> PortResult<Option<FontDisk>>;
    /// Makes the font disk of `system` of the font files in `from` (searched
    /// through) that hold a family `keep` takes, in place of the one before;
    /// `None`, and nothing changed, when no file does.
    fn take_fonts(
        &self,
        system: FontSystem,
        from: &[PathBuf],
        keep: &dyn Fn(&str) -> bool,
    ) -> PortResult<Option<FontDisk>>;
}

pub trait SshKeys {
    /// The profile's public key, made on first use.
    fn ensure(&self, id: &ProfileId) -> PortResult<String>;
    fn private_key(&self, id: &ProfileId) -> PathBuf;
    fn delete(&self, id: &ProfileId) -> PortResult<()>;
    /// The machine applied identifiers anew, and with a new machine-id come new
    /// host keys: what was recorded of the old ones is dropped, so the next login
    /// records the new ones rather than warn of an attack.
    fn forget_host_keys(&self, id: &ProfileId) -> PortResult<()>;
}

pub trait MachineRuntime {
    /// The guest protocol this runtime's VMM speaks: an image's agent must too.
    fn guest_protocol(&self) -> u32;
    /// The kernel a running machine booted (inside its image's folder); none
    /// while it is stopped.
    fn booted_kernel(&self, id: &ProfileId) -> PortResult<Option<PathBuf>>;
    /// The machine's status, asked of the machine itself.
    fn status(&self, id: &ProfileId) -> PortResult<RuntimeStatus>;
    /// What the machine last reported about itself, without asking it (for a
    /// caller that follows many machines and must not wake them). A runtime
    /// that keeps no such record asks.
    fn reported_status(&self, id: &ProfileId) -> PortResult<RuntimeStatus> {
        self.status(id)
    }
    /// The status once the running machine checked its exit again: one it
    /// found down a while ago (as it started) may be back.
    fn check_exit(&self, id: &ProfileId) -> PortResult<RuntimeStatus> {
        self.status(id)
    }
    /// Refuses, without changing anything, a start this runtime would refuse
    /// for a reason known before it (a server whose part is another
    /// release's): a restart asks before it stops the machine.
    fn can_start(&self, _id: &ProfileId) -> PortResult<()> {
        Ok(())
    }
    /// Starts the machine and returns at once.
    fn start(&self, id: &ProfileId, plan: &BootPlan) -> PortResult<()>;
    /// Waits until the machine leaves `Booting` or stops, at most `timeout`.
    fn wait_settled(&self, id: &ProfileId, timeout: Duration) -> PortResult<RuntimeStatus>;
    /// Waits until the machine's process has exited, at most `timeout`.
    fn wait_stopped(&self, id: &ProfileId, timeout: Duration) -> PortResult<RuntimeStatus>;
    /// Asks the guest to power off, and ends it by force after `timeout`.
    fn stop(&self, id: &ProfileId, timeout: Duration) -> PortResult<()>;
    /// Path of the UNIX socket that reaches the guest's sshd.
    fn ssh_socket(&self, id: &ProfileId) -> PathBuf;
    /// Replaces the projects a running machine keeps in sync.
    fn set_projects(&self, id: &ProfileId, projects: &[ProjectPlan]) -> PortResult<()>;
    /// Tells a running machine the host build bridge's mode the person set (ADR 0030):
    /// one it did not start with stops the bridge at once. Only machines of this
    /// computer have a bridge; the others have nothing to stop.
    fn set_host_build_mode(&self, id: &ProfileId, mode: anclav_domain::HostBuildMode) -> PortResult<()> {
        let _ = (id, mode);
        Ok(())
    }
    /// Applies the guest's version of a running machine's project file waiting for
    /// review, if its content still has `hash` (the version the person looked at).
    fn accept_file(&self, id: &ProfileId, project: &str, path: &str, hash: &str) -> PortResult<()>;
    /// The guest's version of a running machine's project file waiting for review.
    fn guest_version(&self, id: &ProfileId, project: &str, path: &str) -> PortResult<GuestVersion>;
    /// Installs packages in a running machine, each download checked against its
    /// digest (ADR 0011), then sets every session's variables to `environment`;
    /// returns the bytes the packages take there.
    fn install(&self, id: &ProfileId, packages: &[Install], environment: &[EnvVar]) -> PortResult<u64>;
    /// Streams and installs a verified host-cached harness artifact in a running machine.
    fn harness_stage(&self, id: &ProfileId, ask: HarnessStageAsk) -> PortResult<HarnessStageAnswer> {
        let _ = (id, ask);
        Err("cached harness staging is not supported by this runtime".into())
    }
    /// Removes packages from a running machine, then sets `environment`.
    fn uninstall(&self, id: &ProfileId, packages: &[PlainName], environment: &[EnvVar]) -> PortResult<()>;
    /// What a running machine does when it is not used from now on; false when
    /// it is not running (it gets the policy at its next start).
    fn set_idle(&self, id: &ProfileId, idle: IdlePolicy) -> PortResult<bool>;
    /// Marks a running machine as active for `reason`; no-op when stopped or unsupported.
    fn touch_activity(&self, id: &ProfileId, reason: IdleReason) -> PortResult<()> {
        let _ = (id, reason);
        Ok(())
    }
    /// Postpones idle auto-stop by `duration`; false when stopped or unsupported.
    fn snooze_idle(&self, id: &ProfileId, duration: Duration) -> PortResult<bool> {
        let _ = (id, duration);
        Ok(false)
    }
    /// Renews (`active = true`) or releases (`active = false`) an active browser viewer lease.
    fn browser_viewer(&self, id: &ProfileId, active: bool) -> PortResult<()> {
        let _ = (id, active);
        Ok(())
    }
    /// Updates the exit IP / country pin of a running machine live; false when
    /// it is not running (it gets the pin at its next start).
    fn set_exit_pin(&self, id: &ProfileId, pin: &ExitPin) -> PortResult<bool> {
        let _ = (id, pin);
        Ok(false)
    }
    /// Opens a one-way `127.0.0.1` forward to `guest_port` in a running local
    /// machine; returns the host loopback port bound (ADR 0023).
    fn port_open(&self, id: &ProfileId, guest_port: u16) -> PortResult<u16> {
        let _ = (id, guest_port);
        Err("port forwarding is not supported for this machine".into())
    }
    /// Closes an active host loopback forward for `guest_port` in a running machine.
    fn port_close(&self, id: &ProfileId, guest_port: u16) -> PortResult<()> {
        let _ = (id, guest_port);
        Ok(())
    }
    /// Updates a running machine's pinned ports set live; false when stopped.
    fn set_pinned_ports(&self, id: &ProfileId, ports: &[u16]) -> PortResult<bool> {
        let _ = (id, ports);
        Ok(false)
    }
    /// Gives a running machine's new sessions these keys; false when it is not
    /// running (it gets them at its next start).
    fn set_session_secrets(&self, id: &ProfileId, secrets: &[SecretVar]) -> PortResult<bool>;
    /// Gives a running machine's harnesses these endpoints (ADR 0016); false when
    /// it is not running (it gets them at its next start).
    fn set_endpoints(&self, id: &ProfileId, endpoints: &[Endpoint]) -> PortResult<bool>;
    /// Fetches an endpoint's model list through a running machine's network.
    fn list_models(&self, id: &ProfileId, ask: &ModelsAsk) -> PortResult<Vec<ModelId>>;
    /// Projects whose last sync before the machine stopped did not finish.
    fn unsynced_projects(&self, id: &ProfileId) -> PortResult<Vec<String>>;
    /// A project's last report with every path: the status lists only the first
    /// few ([`SyncReport::capped`]). `None` when the machine cannot tell (stopped,
    /// before the project's first cycle, or a runtime that keeps no more).
    fn project_report(&self, id: &ProfileId, name: &str) -> PortResult<Option<SyncReport>> {
        let _ = (id, name);
        Ok(None)
    }
    /// Where a running machine's exit is: what its network asked as it started
    /// (waited for while that runs), or (`again`) asks anew. `None` when it is
    /// not running, or a runtime that cannot tell.
    fn exit_address(&self, id: &ProfileId, again: bool) -> PortResult<Option<ExitAddress>> {
        let _ = (id, again);
        Ok(None)
    }
    /// Rotates a running Tor machine's circuit isolation token live.
    fn new_tor_circuit(&self, id: &ProfileId) -> PortResult<()> {
        let _ = id;
        Err("Tor circuit rotation is not supported by this runtime".into())
    }
    /// Asks a running machine to open, show a page in, or close its browser.
    fn browser(&self, id: &ProfileId, request: &BrowserRequest) -> PortResult<()>;
    /// The browser's open tabs as a running machine last told them (ADR 0009);
    /// none from a runtime that cannot tell.
    fn browser_tabs(&self, id: &ProfileId) -> PortResult<BrowserTabs> {
        let _ = id;
        Ok(BrowserTabs::default())
    }
    /// Works on a running machine's browser data while the browser is closed.
    fn browser_data(&self, id: &ProfileId, ask: DataAsk) -> PortResult<Result<DataAnswer, DataRefusal>>;
    /// Installs or removes a browser extension while the browser is closed.
    fn browser_addon(&self, id: &ProfileId, ask: AddonAsk) -> PortResult<Result<AddonAnswer, DataRefusal>> {
        let _ = (id, ask);
        Ok(Err(DataRefusal::NoBrowser))
    }
    /// Works on a running machine's files as its user (ADR 0017).
    fn files(&self, id: &ProfileId, ask: FileAsk) -> PortResult<Result<FileAnswer, FileRefusal>>;
    /// Path of the UNIX socket that reaches the browser's screen while it runs.
    fn view_socket(&self, id: &ProfileId) -> PathBuf;
    /// Removes what the machine's runs left behind (logs, status). It must be stopped.
    fn remove(&self, id: &ProfileId) -> PortResult<()>;
    /// Moves the records a stopped machine's runs left on this computer into
    /// `into` (an encrypted profile's container): none stays readable without its key.
    fn seal_records(&self, id: &ProfileId, into: &Path) -> PortResult<()> {
        let _ = (id, into);
        Ok(())
    }
}

/// Runs a script inside a running machine (over its ssh, as the profile's user).
pub trait GuestShell {
    /// Runs `script` with bash in the profile's machine; returns its standard output.
    fn run_script(&self, profile: &Profile, script: &str) -> PortResult<String>;
}
