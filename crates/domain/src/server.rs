//! The person's own servers, where profiles' machines may live (ADR 0019), and
//! where a profile lives: here or on one of them.
//!
//! What reaches `ssh`'s command line (the host, the user, a key's name) is
//! checked here, so none of it can read as an option.

use std::fmt;
use std::net::IpAddr;
use std::num::NonZeroU16;

use rand::Rng;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::secrets::PublicExit;
use crate::server_health::ServerHealth;
use crate::server_part::RemoteFolder;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ServerError {
    #[error("a server id is 16 lowercase hex digits")]
    Id,
    #[error("a server's name is 1–{max} characters, without control characters")]
    Name { max: usize },
    #[error(
        "the host must be a name or an address: letters, digits, '.', '-' or ':', not starting with '.' or '-'"
    )]
    Host,
    #[error(
        "the user must start with a letter or '_' and use up to 32 lowercase letters, digits, '-' or '_'"
    )]
    User,
    #[error(
        "a key's name is a file name in ~/.ssh: letters, digits, '.', '-' or '_', not starting with '.' or '-'"
    )]
    KeyName,
    #[error("a public key must be one line «ssh-ed25519 AAAA…»")]
    PublicKey,
    #[error("the port must be 1–65535")]
    Port,
    #[error("a server is reached directly, through Tor, an HTTP or SOCKS5 proxy, or a WireGuard tunnel")]
    Route,
    /// The server to go through is missing, is this one, or goes through another.
    #[error("a server goes through another one of yours that is reached without a further server")]
    Via,
}

/// The longest server name the page shows whole.
pub const SERVER_NAME_MAX: usize = 40;
/// A host name's longest form (RFC 1035).
const HOST_MAX: usize = 253;
/// The longest user name Linux's tools take.
const USER_MAX: usize = 32;
/// The longest key file name offered.
const KEY_NAME_MAX: usize = 64;
const SERVER_ID_LEN: usize = 16;
/// The port ssh listens on unless the person says otherwise.
pub const SSH_PORT: NonZeroU16 = match NonZeroU16::new(22) {
    Some(port) => port,
    None => unreachable!(),
};

macro_rules! checked_string {
    ($(#[$doc:meta])* $name:ident, $check:expr) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(String);

        impl $name {
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = ServerError;
            fn try_from(s: String) -> Result<Self, ServerError> {
                let check: fn(&str) -> Result<(), ServerError> = $check;
                check(&s)?;
                Ok(Self(s))
            }
        }

        impl TryFrom<&str> for $name {
            type Error = ServerError;
            fn try_from(s: &str) -> Result<Self, ServerError> {
                Self::try_from(s.to_owned())
            }
        }

        impl From<$name> for String {
            fn from(v: $name) -> Self {
                v.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

checked_string!(
    /// Stable key of a server: names its files here and its profiles' location.
    ServerId,
    |s| {
        let hex = s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if s.len() == SERVER_ID_LEN && hex { Ok(()) } else { Err(ServerError::Id) }
    }
);

checked_string!(
    /// What the person calls the server.
    ServerName,
    |s| {
        let len = s.chars().count();
        if (1..=SERVER_NAME_MAX).contains(&len) && !s.chars().any(char::is_control) && s.trim() == s {
            Ok(())
        } else {
            Err(ServerError::Name { max: SERVER_NAME_MAX })
        }
    }
);

/// A host name, an IPv4 address or an IPv6 address (without brackets).
/// IP literals are canonicalized on construction (RFC 5952 for IPv6;
/// IPv4-mapped IPv6 `::ffff:a.b.c.d` collapses to canonical IPv4).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ServerHost(String);

impl ServerHost {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ServerHost {
    type Error = ServerError;
    fn try_from(s: String) -> Result<Self, ServerError> {
        let ok = (1..=HOST_MAX).contains(&s.len())
            && !s.starts_with(['.', '-'])
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':'));
        if !ok {
            return Err(ServerError::Host);
        }
        let canonical = match s.parse::<IpAddr>() {
            Ok(IpAddr::V6(v6)) => v6
                .to_ipv4_mapped()
                .map_or(IpAddr::V6(v6), IpAddr::V4)
                .to_string(),
            Ok(IpAddr::V4(v4)) => v4.to_string(),
            Err(_) => s,
        };
        Ok(Self(canonical))
    }
}

impl TryFrom<&str> for ServerHost {
    type Error = ServerError;
    fn try_from(s: &str) -> Result<Self, ServerError> {
        Self::try_from(s.to_owned())
    }
}

impl From<ServerHost> for String {
    fn from(v: ServerHost) -> Self {
        v.0
    }
}

impl fmt::Display for ServerHost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

checked_string!(
    /// The server's user the app logs in as.
    ServerUser,
    |s| {
        let mut bytes = s.bytes();
        let first = bytes.next().is_some_and(|b| b.is_ascii_lowercase() || b == b'_');
        let rest = bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'));
        if first && rest && s.len() <= USER_MAX { Ok(()) } else { Err(ServerError::User) }
    }
);

checked_string!(
    /// The name of a key pair in the person's `~/.ssh` (the private half's file).
    KeyName,
    |s| {
        let ok = (1..=KEY_NAME_MAX).contains(&s.len())
            && !s.starts_with(['.', '-'])
            && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'));
        if ok { Ok(()) } else { Err(ServerError::KeyName) }
    }
);

checked_string!(
    /// An ed25519 public key as `authorized_keys` takes it: «ssh-ed25519 <base64>».
    PublicKey,
    |s| {
        let mut parts = s.split(' ');
        let ok = parts.next() == Some("ssh-ed25519")
            && parts
                .next()
                .is_some_and(|b| !b.is_empty() && b.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'=')))
            && parts.next().is_none();
        if ok { Ok(()) } else { Err(ServerError::PublicKey) }
    }
);

impl ServerId {
    pub fn generate(rng: &mut impl Rng) -> Self {
        Self(crate::hex_util::random_hex(rng, SERVER_ID_LEN))
    }
}

/// How the app proves who it is to the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerKey {
    /// A key pair of the person's in `~/.ssh` (a passphrase one through their own
    /// agent).
    Own(KeyName),
    /// A key the app made, whose private half is only in the Keychain; the
    /// public half to put in the server's `authorized_keys`.
    Keychain(PublicKey),
}

pub use crate::server_health::ServerMode;

/// The server's CPU family, as `uname -m` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Arch {
    X86_64,
    Arm64,
}

impl Arch {
    /// `uname -m`'s word; `None` for a family machines cannot run on.
    pub fn from_uname(machine: &str) -> Option<Self> {
        match machine {
            "x86_64" | "amd64" => Some(Self::X86_64),
            "aarch64" | "arm64" => Some(Self::Arm64),
            _ => None,
        }
    }
}

/// One of the person's servers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Server {
    pub id: ServerId,
    pub name: ServerName,
    pub host: ServerHost,
    pub port: NonZeroU16,
    pub user: ServerUser,
    pub key: ServerKey,
    /// How the app reaches it (its secrets are in the Keychain): `System` is
    /// directly; a proxy or WireGuard tunnel hides this computer's address from
    /// the server. Never passed by for a direct connection when it fails.
    #[serde(default = "direct")]
    pub route: PublicExit,
    /// Reached through another of the person's servers (ADR 0019): `route` is
    /// then `None`, so an app that does not know this field reaches nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<ServerId>,
    /// What its last check found; `None` before the first.
    pub arch: Option<Arch>,
    /// Starts again the machines that ran when the server rebooted, once the
    /// app reaches it (ADR 0019); on unless the person turns it off.
    #[serde(default = "auto_start_default")]
    pub auto_start: bool,
    #[serde(default)]
    pub health: ServerHealth,
    /// Where the app keeps its files there; `None`: `~/.local/share/anclav`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<RemoteFolder>,
    /// The pinned host key (`SHA256:…`) the person confirmed is their server's:
    /// a one-time login that hands it a password or their own key goes only there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_key_confirmed: Option<String>,
}

const fn auto_start_default() -> bool {
    true
}

const fn direct() -> PublicExit {
    PublicExit::System
}

impl Server {
    /// A server as added: reached directly, not checked yet, auto start on.
    pub fn new(
        id: ServerId,
        name: ServerName,
        host: ServerHost,
        port: NonZeroU16,
        user: ServerUser,
        key: ServerKey,
    ) -> Self {
        Self {
            id,
            name,
            host,
            port,
            user,
            key,
            route: direct(),
            via: None,
            arch: None,
            auto_start: auto_start_default(),
            health: ServerHealth::Unchecked,
            folder: None,
            host_key_confirmed: None,
        }
    }

    /// New profiles may be placed here: its last check found at least one
    /// runnable mode (`MicroVm` with KVM, or `DirectHost` without KVM).
    pub fn usable(&self) -> bool {
        self.health.usable()
    }

    /// Default execution mode supported by this server from its last check.
    pub fn default_mode(&self) -> Option<ServerMode> {
        self.health.default_mode()
    }

    /// Whether this server can run profiles in `mode`.
    pub fn supports(&self, mode: ServerMode) -> bool {
        self.health.supports(mode)
    }
}

/// Where a profile's machine lives; fixed when the profile is made.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Location {
    /// On this computer (every profile made before servers existed).
    #[default]
    Local,
    Server(ServerId),
}

impl Location {
    pub fn is_local(&self) -> bool {
        matches!(self, Self::Local)
    }

    pub fn server(&self) -> Option<&ServerId> {
        match self {
            Self::Local => None,
            Self::Server(id) => Some(id),
        }
    }
}

#[cfg(test)]
#[path = "server_tests.rs"]
mod tests;
