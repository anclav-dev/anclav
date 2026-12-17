//! Typed errors for the host build bridge (`anclav-host-build`).

use std::path::PathBuf;

use thiserror::Error;

/// Errors returned by host build policy, snapshot, sandbox, and runner stages.
#[derive(Debug, Error)]
pub enum HostBuildError {
    /// Underlying filesystem or process I/O error with operation context.
    #[error("{context}: {source}")]
    Io {
        context: &'static str,
        #[source]
        source: std::io::Error,
    },

    /// A caller-supplied path or identifier failed validation.
    #[error("invalid path {path}: {reason}")]
    InvalidPath { path: PathBuf, reason: &'static str },

    /// A symlink inside the project points outside the project root.
    #[error("symlink escape rejected: {link} -> {target}")]
    SymlinkEscape { link: PathBuf, target: PathBuf },

    /// A regular file with multiple hardlinks (`nlink > 1`) was rejected.
    #[error("hardlinked file rejected: {path} (nlink={nlink})")]
    HardlinkRejected { path: PathBuf, nlink: u64 },

    /// A non-regular special file (FIFO, socket, or device node) was rejected.
    #[error("special file rejected: {path}")]
    SpecialFileRejected { path: PathBuf },

    /// A path passed to the Seatbelt SBPL generator contains forbidden characters
    /// or points to a prohibited sensitive location.
    #[error("invalid sandbox path {path}: {reason}")]
    InvalidSandboxPath { path: PathBuf, reason: &'static str },

    /// The program is not one of the computer's developer tools.
    #[error("not a developer tool on this computer: {tool}")]
    UnsupportedTool { tool: String },

    /// A build argument or project name violated input validation rules.
    #[error("invalid build argument {arg:?}: {reason}")]
    InvalidArgument { arg: String, reason: &'static str },

    /// Creating an isolated project snapshot failed.
    #[error("project snapshot failed: {message}")]
    SnapshotFailed { message: String },

    /// `/usr/bin/sandbox-exec` is unavailable on this host.
    #[error("sandbox executable not found at {path}")]
    SandboxNotAvailable { path: PathBuf },

    /// Build-affecting scripts changed and require explicit host user approval.
    #[error("build requires approval for digest {digest} ({} changed script(s))", changed_scripts.len())]
    PolicyDenied {
        digest: String,
        changed_scripts: Vec<String>,
    },

    /// The run was ended by [`crate::BuildRequest::stop`].
    #[error("stopped: host builds were turned off")]
    Stopped,

    /// Requested operation requires Full host bridge mode.
    #[error("{reason}")]
    RequiresFullMode { reason: &'static str },
}

impl HostBuildError {
    pub(crate) fn io(context: &'static str, source: std::io::Error) -> Self {
        Self::Io { context, source }
    }
}
