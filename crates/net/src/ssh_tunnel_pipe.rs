//! The way an SSH tunnel's `ssh` reaches its server when it is not dialed
//! directly: a program of ours as its `ProxyCommand`.

use std::path::{Path, PathBuf};

/// `<program> <verb> <socket>` as `ssh`'s `ProxyCommand`: a pipe from `ssh` to
/// a socket that reaches the server (the machine's server link).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyPipe {
    pub program: PathBuf,
    pub verb: String,
    pub socket: PathBuf,
}

impl ProxyPipe {
    /// The `ProxyCommand` value: ssh runs it as `exec <command>` itself, so
    /// each path is quoted for the shell, and `%` (ssh's token sign) doubled.
    pub(crate) fn command(&self) -> String {
        let quoted = |p: &Path| {
            format!(
                "'{}'",
                p.to_string_lossy().replace('\'', r"'\''").replace('%', "%%")
            )
        };
        format!("{} {} {}", quoted(&self.program), self.verb, quoted(&self.socket))
    }
}
