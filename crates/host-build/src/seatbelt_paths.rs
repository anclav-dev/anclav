//! Static macOS Seatbelt SBPL path allowlists and denylists ([ADR 0030]).

/// System and Apple developer toolchain roots mounted read-only inside the sandbox.
pub(crate) const SYSTEM_READONLY_SUBPATHS: &[&str] = &[
    "/usr",
    "/bin",
    "/sbin",
    "/System",
    "/Library/Developer",
    "/Library/Frameworks",
    "/Library/Apple",
    "/Applications/Xcode.app",
    "/opt/homebrew/bin",
    "/opt/homebrew/lib",
    "/opt/homebrew/include",
    "/opt/homebrew/Cellar",
    "/opt/homebrew/opt",
    "/opt/homebrew/share",
    "/opt/homebrew/Frameworks",
    "/private/etc",
    "/private/var/db/dyld",
    "/private/var/db/timezone",
    "/private/var/select",
    "/dev/fd",
];

/// Executable roots permitted for `process-exec` and `file-map-executable`.
pub(crate) const SYSTEM_EXEC_SUBPATHS: &[&str] = &[
    "/usr",
    "/bin",
    "/sbin",
    "/System",
    "/Library/Developer",
    "/Library/Frameworks",
    "/Library/Apple",
    "/Applications/Xcode.app",
    "/opt/homebrew/bin",
    "/opt/homebrew/lib",
    "/opt/homebrew/Cellar",
    "/opt/homebrew/opt",
    "/opt/homebrew/Frameworks",
];

/// System/package-manager state and config directories explicitly denied at highest precedence.
pub(crate) const SYSTEM_DENIED_SUBPATHS: &[&str] = &[
    "/opt/homebrew/var",
    "/opt/homebrew/etc",
    "/usr/local/var",
    "/usr/local/etc",
];

/// Individual read-only files/devices needed by standard runtimes.
///
/// `"/"` is included as a literal (never a subpath) because macOS `dyld` opens
/// the root inode at process startup to resolve APFS firmlinks.
pub(crate) const SYSTEM_READONLY_LITERALS: &[&str] = &[
    "/",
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
    "/private/var",
    "/private/var/folders",
    "/private/tmp",
    "/var",
    "/tmp",
    "/etc",
    "/Library",
    "/Applications",
    "/opt",
    "/opt/homebrew",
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
    "Library/Keychains",
    "Documents",
    "Desktop",
    "Downloads",
];
