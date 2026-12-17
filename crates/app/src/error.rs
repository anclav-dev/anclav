use anclav_domain::{
    AddonError, BrowserFinding, BundleError, CookieFileError, DeviceError, EncryptionError, EndpointError,
    EntryError, ExitError, ExitPinError, FolderError, FolderId, KeySetupError, PersonaError, PlanError,
    PortError, PresetError, ProfileId, ProfileMetaError, ProfileNameError, ProfileVaultError, ProjectError,
    ProviderError, ProxyId, ProxyLibraryError, ResourceError, ServerError, ServerId, SnapshotError,
    TemplateError, TemplateId, VariableError,
};
use thiserror::Error;

/// What an adapter reports; use cases add which step it broke.
pub type AdapterError = Box<dyn std::error::Error + Send + Sync + 'static>;

#[path = "error_adapter.rs"]
mod adapter;
pub use adapter::{
    CpuIdentityUnsupported, ExitOnLoginUser, NoAnswer, NotYetOnServer, ServerPartSkew, SyncStateSealed,
    VmmTooOld,
};

#[derive(Debug, Error)]
pub enum AppError {
    #[error("profile {0} not found")]
    NotFound(ProfileId),
    /// Another profile has this name.
    #[error("a profile named {0:?} exists already")]
    Exists(String),
    #[error(transparent)]
    Name(#[from] ProfileNameError),
    #[error(transparent)]
    ProfileMeta(#[from] ProfileMetaError),
    #[error(transparent)]
    Folder(#[from] FolderError),
    #[error("folder {0} not found")]
    FolderNotFound(FolderId),
    #[error(transparent)]
    Template(#[from] TemplateError),
    #[error("template {0} not found")]
    TemplateNotFound(TemplateId),
    #[error(transparent)]
    Device(#[from] DeviceError),
    #[error(transparent)]
    Resources(#[from] ResourceError),
    #[error(transparent)]
    Project(#[from] ProjectError),
    #[error(transparent)]
    Port(#[from] PortError),
    /// A `Script-Gated` host build digest is not 64 lowercase hex characters.
    #[error("host build trust digest must be 64 lowercase hex characters")]
    InvalidTrustDigest,
    /// A host build names something that is not a plain program name.
    #[error("{0:?} is not a program name (a plain file name, never a path)")]
    UnsupportedBuildTool(String),
    #[error(
        "the last sync of {1:?} in machine {0} did not finish: its newest changes are only on \
         its disk (start and stop it to sync them, or delete anyway)"
    )]
    Unsynced(ProfileId, Vec<String>),
    /// The sync state is in the closed container ([`SyncStateSealed`]): unknown, never "all synced".
    #[error(
        "the disk of machine {0} is encrypted and locked, so whether its last project sync finished cannot be \
         read (start and stop it to sync, or delete anyway: `anclav rm {0} --force`)"
    )]
    UnsyncedUnknown(ProfileId),
    #[error(transparent)]
    Preset(#[from] PresetError),
    #[error(transparent)]
    Persona(#[from] PersonaError),
    /// A browser setting the machine cannot back (ADR 0013): not saved.
    #[error("the browser cannot show this: {0:?}")]
    BrowserBlocked(BrowserFinding),
    /// The browser holds its files while it is open.
    #[error("the browser of profile {0} is open: close it first")]
    BrowserOpen(ProfileId),
    /// What failed may quote the data, so only the machine's log says.
    #[error("the browser's data in profile {0} could not be changed; the machine's log says why")]
    BrowserData(ProfileId),
    #[error(transparent)]
    Cookies(#[from] CookieFileError),
    /// A browser session transfer request failed validation or timed out closing the browser.
    #[error(transparent)]
    Transfer(#[from] crate::browser_transfer::TransferError),
    #[error(transparent)]
    Addon(#[from] AddonError),
    #[error(transparent)]
    Provider(#[from] ProviderError),
    #[error(transparent)]
    Endpoint(#[from] EndpointError),
    #[error(transparent)]
    Variable(#[from] VariableError),
    #[error(transparent)]
    Vault(#[from] ProfileVaultError),
    /// Claude Code uses the endpoint: switch it to Anthropic first.
    #[error("Claude Code uses the endpoint {0}: switch it to Anthropic first")]
    EndpointInUse(String),
    /// A catalog entry that does not make a plan: a bug of the catalog, caught by
    /// its tests.
    #[error("the harness catalog: {0}")]
    Catalog(#[from] PlanError),
    #[error("{0} reads no API key; it can only sign in")]
    OnlySignIn(&'static str),
    #[error("{0} is not installed in profile {1}")]
    NotInstalled(&'static str, ProfileId),
    /// Several accounts of a harness (ADR 0037).
    #[error(transparent)]
    Accounts(#[from] crate::account_sets::AccountsRefusal),
    #[error(
        "{} profile folder(s) cannot be read ({}), so nothing was removed: their secrets \
         might look like no profile's",
        .0.len(),
        .0.iter().map(|u| u.folder.as_str()).collect::<Vec<_>>().join(", ")
    )]
    Unreadable(Vec<crate::ports::UnreadableProfile>),
    #[error("the exit of profile {id}: {source}")]
    Exit { id: ProfileId, source: ExitError },
    #[error(transparent)]
    ExitPin(#[from] ExitPinError),
    #[error(transparent)]
    Proxy(#[from] ProxyLibraryError),
    #[error("proxy: {0}")]
    InvalidProxy(ExitError),
    #[error("saved proxy {id}: {source}")]
    ProxyExit { id: ProxyId, source: ExitError },
    #[error("saved proxy {0} not found")]
    ProxyNotFound(ProxyId),
    #[error("a saved proxy with the same type, address and user already exists")]
    ProxyDuplicate,
    #[error("profiles {profiles:?} use saved proxy {id}: detach or switch them first")]
    ProxyInUse { id: ProxyId, profiles: Vec<String> },
    #[error("the entry hop{}: {source}", id.as_ref().map(|i| format!(" of profile {i}")).unwrap_or_default())]
    Entry {
        id: Option<ProfileId>,
        source: EntryError,
    },
    /// The step downloads through the machine's exit, and it has none.
    #[error("the machine of profile {0} has no exit to the network: set one, then restart it")]
    NoExit(ProfileId),
    /// The step downloads through the machine's exit, which does not connect;
    /// `why`: the network's code for it.
    #[error("the exit of profile {0}'s machine does not connect ({1})")]
    ExitDown(ProfileId, String),
    /// The machine's files: the guest refused, or a cap of this computer's.
    #[error("{0}")]
    File(#[from] anclav_domain::FileRefusal),
    /// The step needs the machine running.
    #[error("profile {0} is not running; start it first")]
    NotRunning(ProfileId),
    /// The step needs the machine stopped.
    #[error("profile {0} is running; stop it first")]
    Running(ProfileId),
    /// A machine's disk keeps what was written to it: it grows, never shrinks.
    #[error("the disk is {have} MiB and cannot shrink to {want} MiB")]
    DiskShrink { have: u32, want: u32 },
    #[error("no guest image yet: import one (Settings → Machines & Storage, or `anclav image-import`)")]
    NoImage,
    /// The current image was built for another version of anclav (or before
    /// images had a system layer): machines cannot start from it.
    #[error(
        "the guest image does not match this version of anclav: import the one built with it \
         (Settings → Machines & Storage, or `anclav image-import`)"
    )]
    ImageOutdated,
    /// No published image could be had, for a reason the page names (ADR 0027).
    #[error(transparent)]
    Release(crate::image_ports::ReleaseRefusal),
    /// Checking upstream Camoufox browser releases failed for a typed reason.
    #[error(transparent)]
    BrowserUpdate(crate::browser_update::BrowserUpdateError),
    /// Encrypted profile bundle export, inspect, or import failed.
    #[error(transparent)]
    Bundle(#[from] BundleError),
    /// The machine runs on a VMM older than the app, which cannot do this.
    #[error(
        "machine {0} was started by an older version of anclav: restart it \
         (on a server, update its server part first)"
    )]
    MachineOutdated(ProfileId),
    /// The running machine takes this change only when it starts again, and
    /// the person has not agreed to restart it: nothing was changed.
    #[error("the machine of profile {0} takes this change only when it starts again: nothing was changed")]
    RestartNeeded(ProfileId),
    /// The profile has the browser on, but the machine's image carries no layer
    /// for it.
    #[error(
        "the guest image of profile {0} has no browser: import one built with it \
         (Settings → Machines & Storage, or `anclav image-import`), then restart the machine"
    )]
    NoBrowser(ProfileId),
    #[error(transparent)]
    Server(#[from] ServerError),
    #[error(transparent)]
    Encryption(#[from] EncryptionError),
    #[error(transparent)]
    Snapshot(#[from] SnapshotError),
    #[error("the route to server {id}: {source}")]
    Route { id: ServerId, source: ExitError },
    #[error("server {0} not found")]
    ServerNotFound(ServerId),
    /// The server's last check found something missing (or it was not checked).
    #[error("machines cannot run on server {0:?}: check it first")]
    ServerUnusable(String),
    /// This build of the app carries no remote part for the server's
    /// architecture (`arch`: `x86_64` or `arm64`).
    #[error("this build of anclav has no server part for {arch} servers")]
    NoServerPart { arch: &'static str },
    /// A step of putting the remote part on a server failed there; `said`: the
    /// server's words.
    #[error("{step} on server {server:?} failed: {said}")]
    ServerPartFailed {
        server: String,
        step: &'static str,
        said: String,
    },
    /// Other servers (`servers`) are reached through server `server`.
    #[error("servers {servers:?} are reached through server {server:?}")]
    ServerIsVia { server: String, servers: Vec<String> },
    /// Turning swap off on server `server` would not fit: `in_swap_mib` is in
    /// swap and only `free_mib` of memory is free; nothing was changed.
    #[error("server {server:?}: {in_swap_mib} MB is in swap and only {free_mib} MB of memory is free")]
    ServerSwapNoRoom {
        server: String,
        in_swap_mib: u64,
        free_mib: u64,
    },
    /// Server `server` logs in as a user that is neither root nor allowed
    /// `sudo` without a password: the change needs root, so nothing was done.
    #[error("server {server:?} needs root (or sudo without a password) for this")]
    ServerNeedsRoot { server: String },
    /// The app could not add its key to server `server` with a one-time login.
    #[error("adding the app's key to server {server:?}: {why}")]
    ServerKeySetup { server: String, why: KeySetupError },
    /// Server `server` cannot make a tunnel-only user (its login is neither
    /// root nor allowed `sudo` without a password): its exit key is the login
    /// user's, which never leaves this computer, so it is no exit for a
    /// profile on a server.
    #[error(
        "server {server:?} cannot make a user for tunnels only (its login is neither root nor allowed \
         sudo without a password), so it is an exit only for profiles on this computer"
    )]
    ExitKeyStaysHere { server: String },
    /// Forgetting on this computer only is for server profiles.
    #[error("profile {0} is on this computer; delete it the usual way")]
    NotOnServer(ProfileId),
    /// The server of the profile answers: the usual delete removes its machine there too.
    #[error(
        "the server of profile {0} answers: delete it the usual way, so its machine and disk there go too"
    )]
    ServerAnswers(ProfileId),
    /// Profiles live on the server: they go first.
    #[error("profiles {profiles:?} live on server {server:?}: delete them first")]
    ServerInUse { server: String, profiles: Vec<String> },
    /// The server is the SSH entry hop of `profiles` (by their own entry) or,
    /// `default`, of every profile that inherits the default entry.
    #[error(
        "server {server:?} is the entry hop of {profiles:?} (default entry: {default}): choose another entry first"
    )]
    ServerIsEntry {
        server: String,
        profiles: Vec<String>,
        default: bool,
    },
    /// A Direct VPS server (`DirectHost`) hosts at most one profile (`1 VPS = 1 profile`, ADR 0032).
    #[error("server {server:?} is in Direct VPS mode (1 profile limit) and already hosts {existing:?}")]
    ServerDirectHostLimit { server: String, existing: String },
    /// Action or setting not supported for a `DirectHost` VPS profile (ADR 0032).
    #[error("{feature} is not available in Direct VPS mode")]
    DirectHostUnsupported { feature: &'static str },
    /// An agent asked to move a profile onto this computer's own address: the
    /// person changes that themselves.
    #[error(
        "over MCP a profile is never moved onto this computer's own address (exit 'system'); \
         the person can change it in the app"
    )]
    AgentExitSystem(ProfileId),
    /// An agent asked to change a pinned profile's exit (it would make the pin
    /// learn the new address): the person changes that themselves.
    #[error(
        "profile '{0}' has its exit pinned; over MCP its exit is not changed (the person can change it in the app)"
    )]
    AgentExitPinned(ProfileId),
    /// This action is only available for local profiles; the profile runs on a server.
    #[error("this action is only available for local profiles (profile {0} runs on a server)")]
    OnServer(ProfileId),
    /// The remote server cannot set custom ARM64 `MIDR_EL1` for a profile with custom device identity enabled.
    #[error(transparent)]
    ServerCpuIdentityUnsupported(#[from] CpuIdentityUnsupported),
    /// The server's remote part is not the one this app carries.
    #[error(transparent)]
    ServerPartSkew(#[from] ServerPartSkew),
    /// The profile does not have the browser (ADR 0018).
    #[error("the browser is not installed in profile {0}: `anclav browser-set {0} --enable`")]
    BrowserNotInstalled(ProfileId),
    /// The browser was installed while the machine ran: it has it from its next start.
    #[error("the machine of profile {0} started without the browser: restart it to use the browser")]
    BrowserAfterRestart(ProfileId),
    /// The secret store failed (locked, signed out, not installed...).
    #[error(transparent)]
    Store(#[from] crate::secret_store::StoreError),
    /// The store to move the secrets to is the one they are in, under another name.
    #[error("the secrets are kept there already")]
    SamePlace,
    /// Moving the secrets to another store failed: they are all still in the old
    /// one, which stays in use; `unrestored`: keys the new store could not be put
    /// back for (copies left there).
    #[error("the secrets were not moved ({cause}); they stay where they were")]
    NotMoved {
        cause: Box<AppError>,
        unrestored: Vec<crate::secret_move::MoveKey>,
    },
    #[error("{step}: {source}")]
    Adapter {
        step: &'static str,
        source: AdapterError,
    },
    /// The machine did not answer `step` in time; `reason`: the log's English.
    #[error("{step}: {reason}")]
    Late { step: &'static str, reason: String },
    /// `reason`: the log's English; `fault`: why, as the machine said it.
    #[error("machine {id} did not {goal}: {reason}")]
    Machine {
        id: ProfileId,
        goal: &'static str,
        reason: String,
        fault: Option<anclav_domain::Fault>,
    },
}

/// Adds the failed step to an adapter's error.
pub(crate) trait StepExt<T> {
    fn step(self, step: &'static str) -> Result<T, AppError>;
}

impl<T> StepExt<T> for Result<T, AdapterError> {
    fn step(self, step: &'static str) -> Result<T, AppError> {
        self.map_err(|source| AppError::at(step, source))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_machine_that_does_not_answer_in_time_is_late_not_broken() {
        let silent: Result<(), AdapterError> = Err(Box::new(NoAnswer("the VMM did not answer".into())));
        let late = silent.step("open the browser").unwrap_err();
        assert!(
            matches!(&late, AppError::Late { step: "open the browser", reason } if reason == "the VMM did not answer"),
            "{late:?}"
        );
        let id = ProfileId::try_from("p1").unwrap();
        let there: Result<(), AdapterError> = Err(Box::new(NotYetOnServer(id.clone())));
        let on_server = there.step("start").unwrap_err();
        assert!(matches!(&on_server, AppError::OnServer(p) if *p == id));
        assert!(on_server.to_string().contains("local profiles"), "{on_server}");
        let no_identity: Result<(), AdapterError> =
            Err(Box::new(CpuIdentityUnsupported { server: "box".into() }));
        assert!(matches!(
            no_identity.step("start"),
            Err(AppError::ServerCpuIdentityUnsupported(CpuIdentityUnsupported { server })) if server == "box"
        ));
        assert!(AppError::NoImage.to_string().contains("Machines & Storage"));
        assert!(AppError::ImageOutdated.to_string().contains("Machines & Storage"));
        assert!(AppError::NoBrowser(id).to_string().contains("Machines & Storage"));
        let broken: Result<(), AdapterError> = Err("disk full".into());
        assert!(matches!(broken.step("save"), Err(AppError::Adapter { .. })));
        for err in [
            AddonError::TooLarge,
            AddonError::BadSource,
            AddonError::HashMismatch,
        ] {
            let boxed: Result<(), AdapterError> = Err(Box::new(err));
            assert!(matches!(boxed.step("fetch addon"), Err(AppError::Addon(_))));
        }
        for err in [
            crate::browser_update::BrowserUpdateError::RateLimited,
            crate::browser_update::BrowserUpdateError::NotFound,
            crate::browser_update::BrowserUpdateError::TimedOut,
            crate::browser_update::BrowserUpdateError::Unreachable,
            crate::browser_update::BrowserUpdateError::Malformed,
        ] {
            let boxed: Result<(), AdapterError> = Err(Box::new(err));
            assert!(matches!(
                boxed.step("check browser update"),
                Err(AppError::BrowserUpdate(got)) if got == err
            ));
        }
    }
}
