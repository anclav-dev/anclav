//! Error codes sent to the page (`error.rs`), and the [`ErrorKind`] each maps to.
//! Mirrors `CoreErrorCode` in `web/src/shared/core-error-types.ts`.

use serde::Serialize;

use super::ErrorKind;

/// What happened. The page has words for each; `params` fill them in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Code {
    /// Something the person cannot act on went wrong; `detail` says what, in
    /// the core's words.
    Failed,
    /// The page asked for something the core does not know (a bug of the app).
    Internal,
    ProfileNotFound,
    ProfileExists,
    NameEmpty,
    NameTooLong,
    NameControl,
    /// Profile notes or tags validation error (`why`: notesTooLong, tooManyTags, tagEmpty, tagTooLong, tagInvalid).
    ProfileMeta,
    Hostname,
    User,
    ReservedUser,
    Timezone,
    Locale,
    Cores,
    Memory,
    Disk,
    DiskShrink,
    UnknownCpu,
    Midr,
    MidrApple,
    Running,
    NotRunning,
    /// The profile lives on a server; this action is only available for local profiles.
    OnServer,
    /// The remote server cannot configure custom ARM64 `MIDR_EL1` for a profile with custom device identity enabled; `name`.
    ServerCpuIdentityUnsupported,
    /// The server's remote part is another release's than this app's: `name`,
    /// `installed`, `app`; `newer` is `true` when the server's is the newer one.
    ServerPartSkew,
    ServerNotFound,
    /// The server's last check found something missing; `name`.
    ServerUnusable,
    /// Profiles live on the server; `profiles`.
    ServerInUse,
    /// Server `name` cannot make a tunnel-only user: it is an exit for
    /// profiles on this computer only.
    ExitKeyStaysHere,
    /// Deleting server profile `id` failed on its server; `detail`: why. If the
    /// server is gone for good, `anclav rm <id> --forget-here` removes it here.
    ServerProfileNotDeleted,
    /// The server is an SSH entry hop: of `profiles`, and of the default entry when `default` is `true`.
    ServerIsEntry,
    /// Non-KVM Direct VPS server already hosts a profile (`name`, `existing`).
    ServerDirectHostLimit,
    /// Feature is unavailable in Direct VPS mode (`feature`).
    DirectHostUnsupported,
    /// A Direct VPS profile runs under its own user, and server `name` logs
    /// in as `user` (root): create the server's user, or pick another server.
    DirectHostUser,
    /// Only a Direct VPS profile runs as root (an imported or edited profile
    /// named root for a machine of its own).
    RootUser,
    /// Server `name` needs root (or sudo without a password) for that change.
    ServerNeedsRoot,
    /// Turning swap off on server `name` would not fit: `inSwap` MB in swap,
    /// only `free` MB of memory free; nothing changed.
    ServerSwapNoRoom,
    /// Other servers (`servers`) are reached through this one.
    ServerIsVia,
    /// That address is server `name` (`server`, its id), kept with a route: it
    /// is never dialed from this computer; the exit takes the server itself
    /// (its key pinned by its own check).
    SshExitRouted,
    /// This build carries no server part for the server's architecture; `arch`.
    NoServerPart,
    /// A step of the server part's install failed there; `name`, `step`, and `detail` (for logs/copy).
    ServerPartFailed,
    /// The app's key could not be added to server `name`; `why`: wrongPassword,
    /// noPasswords, hostKeyChanged, noAnswer, route, stillRefused, passwordLine
    /// or other (with ssh's words in `detail`).
    ServerKeySetup,
    /// A server's value the core refused; `why`: host, user, name, keyName,
    /// publicKey, port, route, wireguardMissing or id.
    ServerValue,
    /// Profile container encryption refused (`why`: localUnsupported or serverNoGocryptfs).
    Encryption,
    Busy,
    NoImage,
    ImageOutdated,
    /// No published guest image could be had (ADR 0027); `why`: notPublished,
    /// otherVersion, untrusted, noSpace (`need`, `free`) or cancelled.
    ImageRelease,
    MachineOutdated,
    /// The running machine takes the change only when it starts again; nothing
    /// was changed (the page asks whether to restart it).
    RestartNeeded,
    /// Profile has browser enabled but image has no browser layer.
    NoBrowser,
    /// Profile does not have the browser (ADR 0018).
    BrowserNotInstalled,
    /// Browser installed while machine ran: applies on restart.
    BrowserAfterRestart,
    RunnerMissing,
    CliMissing,
    MachineFailed,
    Unsynced,
    /// The profile's disk is encrypted and locked: whether its last sync finished is unknown (`id`).
    UnsyncedUnknown,
    Unreadable,
    ProjectNotFound,
    ProjectName,
    ProjectFolder,
    Missing,
    NotAFolder,
    IgnorePattern,
    ProjectExists,
    ProjectOverlaps,
    ProjectHome,
    ProjectOwnData,
    ProjectKeys,
    ChooseFolderAgain,
    /// The folder a project from the machine would be saved in holds files already (`folder`).
    ProjectFolderUsed,
    NotInProject,
    FinderFailed,
    BlockedHost,
    BlockedWildcard,
    TooBroad,
    EnvVariable,
    ByPreset,
    NotBlocked,
    ProxyAddress,
    ProxyHost,
    ProxyPort,
    ProxyLogin,
    ProxyPassword,
    /// Pasted proxy line rejected; `why`: empty, lines, scheme, https, shape, portMissing, escape.
    ProxyLine,
    ProxyNotFound,
    ProxyDuplicate,
    ProxyInUse,
    ProxyName,
    PasswordTwice,
    SecretMissing,
    WireGuard,
    /// Invalid Tor bridge line or limit exceeded (`why`: tooMany, empty, tooLong, control, invalid).
    TorBridge,
    /// Invalid SSH proxy exit value or host-key probe failure (`why`: host, port, user, hostKey, privateKey, passphrase, url, keyscan).
    SshExit,
    Screen,
    /// A browser setting's value is not one the browser can show; `what` says which.
    BrowserValue,
    /// More cores for the browser than the machine has (`machine`).
    BrowserCores,
    /// The browser is open and holds its data: close it first.
    BrowserOpen,
    /// The browser's data could not be changed in the machine (its log says why).
    BrowserData,
    /// The browser did not start, or stopped as it started; `detail`: its words.
    BrowserFailed,
    /// The browser showed no screen within its limit; `detail`: what is known.
    BrowserLate,
    /// Machine did not answer within deadline; `detail`: which request.
    MachineLate,
    /// A cookie file that cannot be read; `why`: tooLarge, tooMany or notCookies.
    CookieFile,
    /// Browser extension could not be read or installed; `why` names the reason.
    BrowserAddon,
    /// Checking upstream Camoufox browser releases failed; `why` names the reason.
    BrowserUpdate,
    /// Checking GitHub Releases for a newer desktop app version failed; `why` names the reason.
    AppUpdate,
    /// Browser session transfer failed (`why`: invalidUrl, tooManyCookies,
    /// payloadTooLarge, invalidCookie or browserCloseTimedOut).
    Transfer,
    /// Invalid native messaging host extension ID (`why`: chromeId or firefoxId).
    NativeHostValue,
    PageAddress,
    ViewClosed,
    ApiKey,
    /// Endpoint rejected (ADR 0016); `why`: name, reserved, url, local, plain, place, model, models, count, taken, port, unknown, notAnthropic, list.
    EndpointValue,
    /// Claude Code uses the endpoint: switch it to Anthropic first.
    EndpointInUse,
    /// A secret variable that cannot be kept; `why`: name, system, taken or value.
    VariableValue,
    OnlySignIn,
    NotInstalled,
    /// Several accounts of a harness (ADR 0037); `why`: inUse, notOffered, usesKey, ownFolder, full, nameTaken, name, noSuchSlot or invalid; `harness`.
    Accounts,
    /// The machine has no exit to download through.
    NoExit,
    /// The machine's exit does not connect; `why`: the network's code.
    ExitDown,
    /// Invalid pinned IP or country code (`why`: ip or country).
    ExitPin,
    /// Entry hop incompatible with exit/location (`why`: wireguardExit, wireguardOverWireguard, sshRemote).
    EntryIncompatible,
    HostBuildTrustDigest,
    HostBuildTool,
    /// Project directory scan refused (`why`: symlink, hardlink, specialFile, invalidPath or unreadable).
    HostBuildScan,
    TerminalEnded,
    TerminalAppFailed,
    Clipboard,
    LogDays,
    /// Secret store failures (ADR 0021); `store`: keychain, 1password, bitwarden.
    StoreLocked,
    StorePassword,
    StoreSignedOut,
    StoreMissing,
    StoreLate,
    /// `detail`: what failed, in the core's words (never the program's output).
    StoreFailed,
    /// A vault, folder or collection that cannot be one; `why`: name or collection.
    StorePlace,
    /// The store to move to is the one in use under another name.
    StoreSame,
    /// `vault.enc` master-key recovery key validation or mismatch (`why`: invalidFormat,
    /// invalidChecksum, vaultMismatch or unsupportedStore).
    RecoveryKey,
    // Why a machine or a project's sync stopped working (`anclav_domain::Fault`,
    // `error_codes::fault`); each carries the log's English as `detail`.
    MachineSetup,
    NetworkStopped,
    MachineCrashed,
    AgentSilent,
    AgentFailed,
    BootStopped,
    StatusUnreadable,
    ProjectTooLarge,
    DiskNearlyFull,
    BothChanged,
    SyncUnreachable,
    SyncBroke,
    SyncFailed,
    /// The project folder on this computer is gone or empty: nothing syncs.
    ProjectFolderGone,
    /// Another folder, without most of the project's files, is at its path.
    ProjectFolderReplaced,
    /// Many files deleted at once wait; `count`, `side` (machine: they wait to
    /// be deleted in the machine; computer: on this computer).
    MassDeletion,
    /// Git objects deleted on one side wait for `path` (what replaces them) on
    /// the other; `side` (machine: they wait in the machine; computer: here).
    GitObjectsWaiting,
    /// A change one side cannot take; `path`, `why` (diskFull, nameTooLong,
    /// notWritable, recoveryFull, tooLargeToKeep, other), `side` (machine, computer).
    SyncRefused,
    NoAccount,
    /// Machine refused file work or cap held (ADR 0017); `why`: notFound,
    /// denied, exists, notAFolder, notAFile, tooLarge, busy, noTransfer, failed, olderImage.
    File,
    /// Not a name a file can have in the machine.
    FileName,
    /// The files picked to upload are not known any more: pick them again.
    ChooseFilesAgain,
    FolderNotFound,
    FolderExists,
    /// A folder value refused (`why`: empty, tooLong, control, color or tooMany).
    FolderValue,
    TemplateNotFound,
    TemplateExists,
    /// A template value refused (`why`: empty, tooLong, control or tooMany).
    TemplateValue,
    /// Encrypted profile bundle (`.anclav`) export, inspect, or import failure (`why`).
    Bundle,
    /// Profile Vault entry not found.
    VaultNotFound,
    /// Profile Vault field validation or limit error (`why`).
    VaultValue,
    /// Local disk snapshot not found.
    SnapshotNotFound,
    /// Local disk snapshot validation or safety refusal (`why`).
    Snapshot,
    /// External editor or AI manager launch failure (`why`: unknown, notInstalled, invalidPath, launchFailed).
    ExternalApp,
    /// A newer anclav changed the data (`format`, this copy's `own`): nothing was changed.
    DataNewer,
    /// The settings file cannot be read (`file`): nothing that needs the network starts.
    SettingsUnreadable,
    /// Another anclav process is moving or re-keying the secrets.
    SecretsBusy,
}

impl Code {
    pub(super) fn kind(self) -> ErrorKind {
        match self {
            Self::ProfileNotFound
            | Self::ProjectNotFound
            | Self::Missing
            | Self::ServerNotFound
            | Self::ProxyNotFound
            | Self::FolderNotFound
            | Self::TemplateNotFound
            | Self::VaultNotFound
            | Self::SnapshotNotFound => ErrorKind::NotFound,
            Self::ProfileExists | Self::FolderExists | Self::TemplateExists => ErrorKind::Exists,
            Self::Running | Self::RestartNeeded => ErrorKind::Running,
            Self::NotRunning => ErrorKind::NotRunning,
            Self::DiskShrink => ErrorKind::DiskShrink,
            Self::NoImage | Self::ImageOutdated | Self::NoBrowser => ErrorKind::NoImage,
            Self::MachineOutdated => ErrorKind::Outdated,
            Self::NoExit | Self::ExitDown => ErrorKind::Offline,
            Self::StoreLocked | Self::StorePassword => ErrorKind::Locked,
            Self::Failed
            | Self::Internal
            | Self::Busy
            | Self::ImageRelease
            | Self::RunnerMissing
            | Self::CliMissing
            | Self::MachineFailed
            | Self::Unsynced
            | Self::UnsyncedUnknown
            | Self::Unreadable
            | Self::FinderFailed
            | Self::SecretMissing
            | Self::ViewClosed
            | Self::TerminalEnded
            | Self::TerminalAppFailed
            | Self::Clipboard
            | Self::BrowserOpen
            | Self::BrowserNotInstalled
            | Self::BrowserAfterRestart
            | Self::BrowserData
            | Self::BrowserFailed
            | Self::BrowserLate
            | Self::BrowserUpdate
            | Self::AppUpdate
            | Self::MachineLate
            | Self::MachineSetup
            | Self::NetworkStopped
            | Self::MachineCrashed
            | Self::AgentSilent
            | Self::AgentFailed
            | Self::BootStopped
            | Self::StatusUnreadable
            | Self::ProjectTooLarge
            | Self::DiskNearlyFull
            | Self::BothChanged
            | Self::SyncUnreachable
            | Self::SyncBroke
            | Self::SyncFailed
            | Self::ProjectFolderGone
            | Self::ProjectFolderReplaced
            | Self::MassDeletion
            | Self::GitObjectsWaiting
            | Self::SyncRefused
            | Self::NoAccount
            | Self::OnServer
            | Self::ServerCpuIdentityUnsupported
            | Self::ServerPartSkew
            | Self::ServerUnusable
            | Self::ServerInUse
            | Self::ServerIsEntry
            | Self::ServerProfileNotDeleted
            | Self::ProxyInUse
            | Self::NoServerPart
            | Self::ServerPartFailed
            | Self::StoreSignedOut
            | Self::StoreMissing
            | Self::StoreLate
            | Self::StoreFailed
            | Self::HostBuildScan
            | Self::File
            | Self::ExternalApp
            | Self::DataNewer
            | Self::SettingsUnreadable
            | Self::SecretsBusy => ErrorKind::Failed,
            _ => ErrorKind::Invalid,
        }
    }
}
