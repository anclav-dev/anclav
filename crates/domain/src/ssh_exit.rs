//! Native SSH dynamic SOCKS5 exit (`Exit::Ssh`, ADR 0034).
//!
//! Pure domain types, strict input validation (preventing OpenSSH option and
//! `known_hosts` injection), host-key SHA-256 fingerprinting, and secret
//! hygiene (`Drop` zeroization + redacted `Debug`).

use std::fmt;

use serde::Deserialize;
use thiserror::Error;
use zeroize::Zeroize as _;

use crate::proxy::{ProxyNames, is_local_host};
use crate::server::ServerId;

#[path = "ssh_jump.rs"]
mod jump;
pub use jump::{PublicSshJumpHost, SshJumpHost};
#[path = "ssh_exit_validate.rs"]
mod validate;
#[path = "ssh_exit_wire.rs"]
mod wire;

pub use validate::{
    parse_ssh_exit_url, ssh_host_key_fingerprint, validate_ssh_host, validate_ssh_host_key,
    validate_ssh_passphrase, validate_ssh_port, validate_ssh_private_key, validate_ssh_user,
};

use validate::{
    canonicalize_ssh_host, format_endpoint_label, format_known_hosts_line, validate_all_fields,
};

/// Default TCP port for SSH connections.
pub const DEFAULT_SSH_PORT: u16 = 22;
/// Maximum accepted size of an SSH private key in bytes (64 KiB).
pub const MAX_SSH_PRIVATE_KEY_BYTES: usize = 64 * 1024;
/// Maximum accepted size of an SSH private-key passphrase in bytes (4 KiB).
pub const MAX_SSH_PASSPHRASE_BYTES: usize = 4096;

const fn default_ssh_port() -> u16 {
    DEFAULT_SSH_PORT
}

/// Validation errors for [`SshExit`], [`PublicSshExit`], and SSH exit URLs.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SshExitError {
    #[error("SSH host must be a valid hostname or IP address")]
    InvalidHost,
    #[error("SSH port must be 1–65535")]
    InvalidPort,
    #[error("SSH user must be 1–64 ASCII characters ([A-Za-z0-9._-]) and not start with '-'")]
    InvalidUser,
    #[error("SSH host key must be a valid OpenSSH public key line (<key-type> <base64>)")]
    InvalidHostKey,
    #[error("SSH private key must be a valid PEM or OpenSSH private key (at most 64 KiB)")]
    InvalidPrivateKey,
    #[error("SSH passphrase must be at most 4096 bytes without control characters")]
    InvalidPassphrase,
    #[error("SSH URL must be ssh://user@host[:port] without password, path, query, or fragment")]
    InvalidUrl,
    #[error("an SSH exit accepts one jump host and no saved server route")]
    InvalidJump,
}

/// Complete SSH proxy exit including its private key and optional passphrase.
///
/// Secrets are wiped on drop (`Zeroize`) and never formatted in `Debug` or `Display`.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "RawSshExit")]
pub struct SshExit {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub host_key: String,
    pub names: ProxyNames,
    pub private_key: String,
    pub passphrase: Option<String>,
    /// The person's kept server this exit goes to (ADR 0034): the machine's
    /// server link reaches it the way the server is kept (directly, Tor, a
    /// proxy, WireGuard, another server). Only a name: how to reach it is
    /// never part of the exit, nor of anything stored or imported.
    pub server: Option<ServerId>,
    /// A single independently authenticated bastion, exclusive with a saved server.
    pub jump: Option<Box<SshJumpHost>>,
}

/// Public SSH proxy exit metadata safe to store in `profile.json`, CLI, UI, and MCP output.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "RawPublicSshExit")]
pub struct PublicSshExit {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub host_key: String,
    pub names: ProxyNames,
    pub has_passphrase: bool,
    /// The person's kept server this exit goes to (see [`SshExit::server`]).
    pub server: Option<ServerId>,
    /// A single independently authenticated bastion, exclusive with a saved server.
    pub jump: Option<Box<PublicSshJumpHost>>,
}

#[derive(Deserialize)]
struct RawSshExit {
    host: wire::Host<SshJumpHost>,
    #[serde(default = "default_ssh_port")]
    port: u16,
    user: String,
    host_key: String,
    #[serde(default)]
    names: ProxyNames,
    private_key: String,
    #[serde(default)]
    passphrase: Option<String>,
    #[serde(default)]
    server: Option<ServerId>,
}

#[derive(Deserialize)]
struct RawPublicSshExit {
    host: wire::Host<PublicSshJumpHost>,
    #[serde(default = "default_ssh_port")]
    port: u16,
    user: String,
    host_key: String,
    #[serde(default)]
    names: ProxyNames,
    #[serde(default)]
    has_passphrase: bool,
    #[serde(default)]
    server: Option<ServerId>,
}

impl TryFrom<RawSshExit> for SshExit {
    type Error = SshExitError;

    fn try_from(raw: RawSshExit) -> Result<Self, Self::Error> {
        let (host, jump) = raw.host.parts();
        let mut exit = Self::new(
            &host,
            raw.port,
            &raw.user,
            &raw.host_key,
            raw.names,
            raw.private_key,
            raw.passphrase,
        )?;
        exit.server = raw.server;
        exit.jump = jump;
        exit.validate()?;
        Ok(exit)
    }
}

impl TryFrom<RawPublicSshExit> for PublicSshExit {
    type Error = SshExitError;

    fn try_from(raw: RawPublicSshExit) -> Result<Self, Self::Error> {
        let (host, jump) = raw.host.parts();
        validate_ssh_host(&host)?;
        validate_ssh_port(raw.port)?;
        validate_ssh_user(&raw.user)?;
        let (canonical_key, _) = validate_ssh_host_key(&raw.host_key)?;
        let jump = jump.map(|j| j.canonicalize().map(Box::new)).transpose()?;
        let exit = Self {
            host: canonicalize_ssh_host(&host),
            port: raw.port,
            user: raw.user,
            host_key: canonical_key,
            names: raw.names,
            has_passphrase: raw.has_passphrase,
            server: raw.server,
            jump,
        };
        exit.validate()?;
        Ok(exit)
    }
}

impl Drop for SshExit {
    fn drop(&mut self) {
        self.private_key.zeroize();
        if let Some(pass) = &mut self.passphrase {
            pass.zeroize();
        }
    }
}

impl fmt::Debug for SshExit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SshExit")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("user", &self.user)
            .field("host_key", &self.host_key)
            .field("fingerprint", &self.fingerprint())
            .field("names", &self.names)
            .field("private_key", &"***")
            .field("passphrase", &self.passphrase.as_ref().map(|_| "***"))
            .field("jump", &self.jump)
            .field("server", &self.server)
            .finish()
    }
}

impl fmt::Display for SshExit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.endpoint_label())
    }
}

impl fmt::Display for PublicSshExit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.endpoint_label())
    }
}

impl SshExit {
    pub(crate) fn metadata(&self) -> PublicSshExit {
        PublicSshExit {
            host: self.host.clone(),
            port: self.port,
            user: self.user.clone(),
            host_key: self.host_key.clone(),
            names: self.names,
            has_passphrase: self.passphrase.as_ref().is_some_and(|p| !p.is_empty()),
            jump: self.jump.as_ref().map(|j| Box::new(j.metadata())),
            server: self.server.clone(),
        }
    }

    /// Constructs and validates an [`SshExit`], lowercasing `host`, canonicalizing
    /// `host_key` to `<key-type> <base64>`, and normalizing an empty passphrase to `None`.
    pub fn new(
        host: &str,
        port: u16,
        user: &str,
        host_key: &str,
        names: ProxyNames,
        mut private_key: String,
        mut passphrase: Option<String>,
    ) -> Result<Self, SshExitError> {
        let validated = validate_all_fields(host, port, user, host_key, &private_key, passphrase.as_deref());
        match validated {
            Ok(canonical_key) => {
                let normalized_pass = passphrase.take().filter(|p| !p.is_empty());
                Ok(Self {
                    host: canonicalize_ssh_host(host),
                    port,
                    user: user.to_owned(),
                    host_key: canonical_key,
                    names,
                    private_key,
                    passphrase: normalized_pass,
                    server: None,
                    jump: None,
                })
            }
            Err(err) => {
                private_key.zeroize();
                if let Some(ref mut pass) = passphrase {
                    pass.zeroize();
                }
                Err(err)
            }
        }
    }

    /// The same exit, going to the person's kept server `server`.
    #[must_use]
    pub fn at_server(mut self, server: Option<ServerId>) -> Self {
        self.server = server;
        self
    }

    /// Returns a copy with an updated DNS resolution mode (`ProxyNames`).
    #[must_use]
    pub fn with_names(mut self, names: ProxyNames) -> Self {
        self.names = names;
        self
    }

    /// Re-validates every field of this SSH exit.
    pub fn validate(&self) -> Result<(), SshExitError> {
        if let Some(jump) = &self.jump {
            if self.server.is_some() {
                return Err(SshExitError::InvalidJump);
            }
            jump.validate()?;
        }
        let _ = validate_all_fields(
            &self.host,
            self.port,
            &self.user,
            &self.host_key,
            &self.private_key,
            self.passphrase.as_deref(),
        )?;
        Ok(())
    }

    /// Computes the OpenSSH `SHA256:<base64>` fingerprint of `host_key`.
    pub fn fingerprint(&self) -> String {
        ssh_host_key_fingerprint(&self.host_key).unwrap_or_default()
    }

    /// Formats a single OpenSSH `known_hosts` line for this endpoint.
    ///
    /// Uses `[host]:port <key-type> <base64>` when `port != 22` and
    /// `host <key-type> <base64>` on port 22 (matching OpenSSH `hostfile.c`).
    pub fn known_hosts_line(&self) -> String {
        format_known_hosts_line(&self.host, self.port, &self.host_key)
    }

    /// Formats a public `ssh://user@host[:port]` label (bracketing IPv6 hosts).
    pub fn endpoint_label(&self) -> String {
        format_endpoint_label(&self.user, &self.host, self.port)
    }

    /// Whether the SSH host resolves to this machine or a private network.
    pub fn is_local(&self) -> bool {
        is_local_host(self.jump.as_ref().map_or(&self.host, |j| &j.host))
    }
}

impl PublicSshExit {
    /// Re-validates every public field of this SSH exit.
    pub fn validate(&self) -> Result<(), SshExitError> {
        if let Some(jump) = &self.jump {
            if self.server.is_some() {
                return Err(SshExitError::InvalidJump);
            }
            jump.validate()?;
        }
        validate_ssh_host(&self.host)?;
        validate_ssh_port(self.port)?;
        validate_ssh_user(&self.user)?;
        let _ = validate_ssh_host_key(&self.host_key)?;
        Ok(())
    }

    /// Computes the OpenSSH `SHA256:<base64>` fingerprint of `host_key`.
    pub fn fingerprint(&self) -> String {
        ssh_host_key_fingerprint(&self.host_key).unwrap_or_default()
    }

    /// Formats a single OpenSSH `known_hosts` line for this endpoint.
    ///
    /// Uses `[host]:port <key-type> <base64>` when `port != 22` and
    /// `host <key-type> <base64>` on port 22 (matching OpenSSH `hostfile.c`).
    pub fn known_hosts_line(&self) -> String {
        format_known_hosts_line(&self.host, self.port, &self.host_key)
    }

    /// Formats a public `ssh://user@host[:port]` label (bracketing IPv6 hosts).
    pub fn endpoint_label(&self) -> String {
        format_endpoint_label(&self.user, &self.host, self.port)
    }

    /// Whether the SSH host is this machine or a private network.
    pub fn is_local(&self) -> bool {
        is_local_host(self.jump.as_ref().map_or(&self.host, |j| &j.host))
    }
}

#[cfg(test)]
#[path = "ssh_exit_tests.rs"]
mod tests;
