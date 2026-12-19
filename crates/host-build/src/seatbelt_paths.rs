//! Static macOS Seatbelt SBPL path allowlists and denylists ([ADR 0030]).

/// Apple's system, readable by a build: the sealed system volume's folders and Apple's
/// developer components. Nothing the person installed: not `/usr/local`, `/opt`,
/// `/Library/Frameworks` or `/Applications` (the selected Xcode comes as a root of its own).
/// Of `/System` only what programs load and read ([`SYSTEM_FOLDERS`]), never `/System/Volumes`
/// nor the data-volume folders firmlinked into it ([`SYSTEM_DENIED_SUBPATHS`]).
pub(crate) const SYSTEM_READONLY_SUBPATHS: &[&str] = &[
    "/usr",
    "/bin",
    "/sbin",
    "/Library/Developer",
    "/Library/Apple",
    "/private/etc/ssl",
    "/private/var/db/dyld",
    "/private/var/db/timezone",
    "/private/var/select",
    "/dev/fd",
];

/// The system programs a build may start besides the developer tools and its own outputs
/// (checked with real toolchains: `tests/sandbox_toolchains.rs`):
///
/// - `/bin`: the shells (`sh`, `bash`, `zsh`) Makefiles, configure scripts, Xcode's
///   «Run Script» phases and `build.rs` scripts run, and the core file utilities they call;
/// - `/usr/bin`: `xcrun` and the launchers that run the selected developer directory's
///   tools by their usual names (`cc`, `make`, `git`, `python3`), `env` (script first
///   lines), the text tools scripts use (`sed`, `awk`, `grep`, `tr`, `find`, `uname`) and
///   Xcode's own steps (`codesign`, `ditto`, `plutil`);
/// - `/usr/sbin`: `sysctl`, how build scripts read the number of cores;
/// - `/usr/libexec`: `PlistBuddy` (build numbers in «Run Script» phases), `path_helper`
///   (login shells' `/etc/profile`);
/// - `/Library/Developer`: Apple's developer components the tools start (Xcode's helpers);
/// - `/Library/Apple`: Rosetta, for Intel build outputs.
pub(crate) const SYSTEM_EXEC_SUBPATHS: &[&str] = &[
    "/bin",
    "/usr/bin",
    "/usr/sbin",
    "/usr/libexec",
    "/Library/Developer",
    "/Library/Apple",
];

/// The folders of `/System` programs load and read (checked with clang, `cc`, `make`, rustc,
/// cargo, python3, perl, git and `xcrun`: `tests/sandbox_toolchains.rs`): the frameworks, perl's
/// and Tcl's libraries, `OpenSSL`'s settings and the text encodings, the cryptexes (Safari's
/// and the OS's libraries) and Mac Catalyst's. Not the rest of `/System/Library`: its
/// `Kernels` name the exact kernel build, and several of its folders are the data volume's
/// (firmlinks, [`SYSTEM_DENIED_SUBPATHS`]).
pub(crate) const SYSTEM_FOLDERS: &[&str] = &[
    "/System/Library/Frameworks",
    "/System/Library/PrivateFrameworks",
    "/System/Library/SubFrameworks",
    "/System/Library/Perl",
    "/System/Library/Tcl",
    "/System/Library/OpenSSL",
    "/System/Library/TextEncodings",
    "/System/Cryptexes",
    "/System/iOSSupport",
];

/// Where the libraries and frameworks programs load live (mapped executable, never started).
pub(crate) const SYSTEM_LIBRARY_SUBPATHS: &[&str] = &[
    "/usr/lib",
    "/System/Library/Frameworks",
    "/System/Library/PrivateFrameworks",
    "/System/Library/SubFrameworks",
    "/System/Library/Perl",
    "/System/Cryptexes",
    "/System/iOSSupport",
];

/// User-installed software roots denied by default (after `/usr` is allowed and
/// before any explicit `extra_readonly_roots` carve-outs), so unenabled Homebrew
/// or `/usr/local` software stays invisible while explicitly enabled tool roots
/// inside them (e.g. `/opt/homebrew/Cellar/...`) remain usable in Safe mode.
pub(crate) const USER_INSTALLED_DENIED_SUBPATHS: &[&str] = &["/opt", "/usr/local"];

/// Denied at highest precedence: sensitive service configs and data under
/// Homebrew and `/usr/local` (`var`, `etc`), the Mac's SSH host keys
/// (`/private/etc/ssh`), and the volumes mounted under `/System/Volumes` (real
/// paths, not the firmlinked data folders): a file named by the hardware UUID
/// (`xarts`), the volume-group UUIDs (`Preboot`, `iSCPreboot`), pre-login logs
/// naming the exact build, factory data (`Hardware`), the data volume's top
/// level. Toolchains need none of it: the shared library cache is mapped by the
/// kernel at start (checked with clang, rustc, cargo, make, python3).
///
/// Also denied: every data-volume folder firmlinked into the system volume
/// (`/usr/share/firmlinks`; a test checks this list against the Mac's own file): under them
/// lie a `<volume-group UUID>.plist` naming the exact build, the size of the person's data,
/// their downloaded language assets, installed printer drivers. And the kernels (their exact
/// build) and Apple's install receipts (when each part was installed).
pub(crate) const SYSTEM_DENIED_SUBPATHS: &[&str] = &[
    "/opt/homebrew/var",
    "/opt/homebrew/etc",
    "/usr/local/var",
    "/usr/local/etc",
    "/private/etc/ssh",
    "/System/Volumes",
    "/System/Library/Caches",
    "/System/Library/Assets",
    "/System/Library/PreinstalledAssets",
    "/System/Library/AssetsV2",
    "/System/Library/PreinstalledAssetsV2",
    "/System/Library/CoreServices/CoreTypes.bundle/Contents/Library",
    "/System/Library/Speech",
    "/usr/libexec/cups",
    "/usr/share/snmp",
    "/System/Library/Kernels",
    "/System/Library/KernelCollections",
    "/System/Library/PrelinkedKernels",
    "/Library/Apple/System/Library/Receipts",
    "/Library/Receipts",
    "/private/var/db/receipts",
];

/// Denied at highest precedence: the files that name this Mac's exact system build
/// (`SystemVersion.plist`, its platform and compatibility copies, `iOSSystemVersion.plist`,
/// `RestoreVersion.plist`). Builds do not need them while `SDKROOT` names the SDK.
pub(crate) const SYSTEM_DENIED_REGEXES: &[&str] =
    &[r"^/System/(.+/)?Library/CoreServices/[^/]*Version[^/]*\.plist$"];

/// Single system files denied at highest precedence: `/etc/localtime` names the Mac's time
/// zone (a build runs with `TZ=UTC`).
pub(crate) const SYSTEM_DENIED_LITERALS: &[&str] = &["/private/etc/localtime"];

/// Individual read-only files/devices needed by standard runtimes.
///
/// `"/"` is included as a literal (never a subpath) because macOS `dyld` opens
/// the root inode at process startup to resolve APFS firmlinks.
///
/// Of `/private/etc` only what programs read to run (never `hosts`, the firewall's
/// rules, installed software's `paths.d`, a VPN's folder: they name the person's
/// own setup).
pub(crate) const SYSTEM_READONLY_LITERALS: &[&str] = &[
    "/",
    "/private/etc/services",
    "/private/etc/protocols",
    "/private/etc/shells",
    "/private/etc/passwd",
    "/private/etc/group",
    "/private/etc/profile",
    "/private/etc/bashrc",
    "/private/etc/zshenv",
    "/private/etc/zshrc",
    "/private/etc/zprofile",
    "/private/var/db/xcode_select_link",
    "/dev/null",
    "/dev/zero",
    "/dev/urandom",
    "/dev/random",
    "/dev/dtracehelper",
];

/// Top-level directories whose metadata may be read for symlink traversal.
pub(crate) const BASE_METADATA_LITERALS: &[&str] = &[
    "/",
    "/Users",
    "/private",
    "/private/etc",
    "/private/var",
    "/private/var/folders",
    "/private/tmp",
    "/var",
    "/tmp",
    "/etc",
    "/Library",
    "/Applications",
    "/dev",
];

/// Sensitive directories and files inside the user's real home denied at highest precedence.
pub(crate) const SENSITIVE_HOME_SUBPATHS: &[&str] = &[
    ".ssh",
    ".aws",
    ".gnupg",
    ".config",
    ".kube",
    ".docker",
    ".netrc",
    ".npmrc",
    ".git-credentials",
    ".cargo/credentials",
    ".cargo/credentials.toml",
    ".rustup/settings.toml",
    "Library/Keychains",
    "Library/Developer/Xcode/DerivedData",
    "Library/Developer/Xcode/UserData/Provisioning Profiles",
    "Library/Developer/CoreSimulator/Devices",
    "Library/MobileDevice/Provisioning Profiles",
    "Documents",
    "Desktop",
    "Downloads",
];
