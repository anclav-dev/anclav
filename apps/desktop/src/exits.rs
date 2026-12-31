//! A network exit as the page sends it. The page never holds a saved password: an
//! empty password field keeps the one stored for the same proxy and user.

use std::fmt;

use crate::AppHandle;
use anclav_app::{ExitFor, MachineRuntime};
use anclav_domain::{
    Exit, ExitError, ExitPin, ParsedProxy, Proxy, ProxyKind, ProxyLine, ProxyLineError, ProxyNames,
    TorConfig, TorError, WireGuardError,
};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::core::Core;
use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;
use crate::proxy_views::typed_proxy;
use crate::ssh_exit;
use crate::views::{self, ProfileDetail};

#[derive(Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExitInput {
    /// none, system, tor, http, socks5, or ssh (a WireGuard exit comes from a file).
    pub kind: String,
    /// `host:port`, `[v6 address]:port` for a proxy.
    #[serde(default)]
    pub endpoint: Option<String>,
    #[serde(default)]
    pub user: Option<String>,
    /// A new password; empty or missing keeps the saved one.
    #[serde(default)]
    pub password: Option<String>,
    /// proxy or host: who resolves names for a proxy or SSH exit.
    #[serde(default)]
    pub names: Option<String>,
    /// Optional Tor bridge lines when `kind == "tor"`.
    #[serde(default)]
    pub bridges: Option<Vec<String>>,
    /// SSH proxy exit host when `kind == "ssh"`.
    #[serde(default)]
    pub host: Option<String>,
    /// SSH proxy exit port when `kind == "ssh"` (defaults to 22).
    #[serde(default)]
    pub port: Option<u16>,
    /// Pinned OpenSSH public host key (`<key-type> <base64>`) when `kind == "ssh"`.
    #[serde(default)]
    pub host_key: Option<String>,
    /// Inline PEM/OpenSSH private key; empty keeps saved or resolves `from_server_id`.
    #[serde(default)]
    pub private_key: Option<String>,
    /// A private key picked from a file (`pick_ssh_exit_key_file`), kept in Rust.
    #[serde(default)]
    pub private_key_token: Option<String>,
    /// Optional SSH key passphrase; empty keeps saved unless `clear_passphrase` is true.
    #[serde(default)]
    pub passphrase: Option<String>,
    /// Explicitly clears any saved SSH key passphrase on update.
    #[serde(default)]
    pub clear_passphrase: bool,
    /// Standalone bastion for an SSH exit.
    pub jump: Option<Box<ssh_exit::JumpInput>>,
    /// Optional saved Remote Server ID whose private key and pinned host key are reused inside Rust.
    #[serde(default)]
    pub from_server_id: Option<String>,
}

impl Zeroize for ExitInput {
    fn zeroize(&mut self) {
        self.password.zeroize();
        self.private_key.zeroize();
        self.private_key_token.zeroize();
        self.passphrase.zeroize();
        self.jump = None;
    }
}

impl Drop for ExitInput {
    fn drop(&mut self) {
        self.zeroize();
    }
}

impl ZeroizeOnDrop for ExitInput {}

impl fmt::Debug for ExitInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExitInput")
            .field("kind", &self.kind)
            .field("endpoint", &self.endpoint)
            .field("user", &self.user)
            .field("password", &self.password.as_ref().map(|_| "[redacted]"))
            .field("names", &self.names)
            .field("bridges", &self.bridges.as_ref().map(Vec::len))
            .field("host", &self.host)
            .field("port", &self.port)
            .field("host_key", &self.host_key)
            .field("private_key", &self.private_key.as_ref().map(|_| "[redacted]"))
            .field("private_key_token", &self.private_key_token.as_ref().map(|_| "[redacted]"))
            .field("passphrase", &self.passphrase.as_ref().map(|_| "[redacted]"))
            .field("clear_passphrase", &self.clear_passphrase)
            .field("from_server_id", &self.from_server_id)
            .field("jump", &self.jump.is_some())
            .finish()
    }
}

pub fn exit_from(input: &ExitInput, current: &Exit) -> Result<Exit, CommandError> {
    exit_from_inner(None, input, current, ExitFor::ThisComputer)
}

/// `exit_for`: where the machine of the profile the exit is for runs.
pub fn exit_from_core(
    core: &Core,
    input: &ExitInput,
    current: &Exit,
    exit_for: ExitFor,
) -> Result<Exit, CommandError> {
    exit_from_inner(Some(core), input, current, exit_for)
}

fn exit_from_inner(
    core: Option<&Core>,
    input: &ExitInput,
    current: &Exit,
    exit_for: ExitFor,
) -> Result<Exit, CommandError> {
    let proxy = |input: &ExitInput| -> Result<Proxy, CommandError> {
        let previous = match (input.kind.as_str(), current) {
            ("http", Exit::Http(p)) | ("socks5", Exit::Socks5(p)) => Some(p),
            _ => None,
        };
        let proxy = typed_proxy(
            input.endpoint.as_deref(),
            input.user.as_deref(),
            input.password.as_deref(),
            previous,
        )?;
        let names = match input.names.as_deref() {
            Some("host") => ProxyNames::Host,
            _ => ProxyNames::Proxy,
        };
        Ok(proxy.with_names(names))
    };
    match input.kind.as_str() {
        "none" => Ok(Exit::None),
        "system" => Ok(Exit::System),
        "tor" => Ok(Exit::Tor(TorConfig::new(
            input.bridges.clone().unwrap_or_default(),
        )?)),
        "http" => Ok(Exit::Http(proxy(input)?)),
        "socks5" => Ok(Exit::Socks5(proxy(input)?)),
        "ssh" => ssh_exit::resolve_ssh_exit(core, input, current, exit_for),
        "wireguard" => Err(CommandError::internal(
            "a WireGuard exit comes from its .conf file",
        )),
        other => Err(CommandError::internal(format!("unknown exit {other}"))),
    }
}

/// A pasted proxy line as the form fills itself from it. The password goes to the
/// page once, to be typed into its field as any password is; it is never logged.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyLineView {
    /// http or socks5; absent when the line names no scheme (the type stays).
    kind: Option<&'static str>,
    endpoint: String,
    user: Option<String>,
    password: Option<String>,
}

impl fmt::Debug for ProxyLineView {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProxyLineView")
            .field("kind", &self.kind)
            .field("endpoint", &self.endpoint)
            .field("user", &self.user)
            .field("password", &self.password.as_ref().map(|_| "***"))
            .finish()
    }
}

impl From<ParsedProxy> for ProxyLineView {
    fn from(p: ParsedProxy) -> Self {
        Self {
            kind: p.kind.map(|k| match k {
                ProxyKind::Http => "http",
                ProxyKind::Socks5 => "socks5",
            }),
            endpoint: p.endpoint(),
            user: p.user,
            password: p.password,
        }
    }
}

impl From<ProxyLineError> for CommandError {
    fn from(e: ProxyLineError) -> Self {
        let why = match e {
            ProxyLineError::Host => return Self::new(Code::ProxyHost),
            ProxyLineError::Port => return Self::new(Code::ProxyPort),
            ProxyLineError::Credentials => return Self::new(Code::ProxyLogin),
            ProxyLineError::PasswordMissing => return Self::new(Code::ProxyPassword),
            ProxyLineError::Empty => "empty",
            ProxyLineError::SeveralLines => "lines",
            ProxyLineError::Scheme => "scheme",
            ProxyLineError::Https => "https",
            ProxyLineError::Shape => "shape",
            ProxyLineError::PortMissing => "portMissing",
            ProxyLineError::Escape => "escape",
        };
        Self::new(Code::ProxyLine).with("why", why)
    }
}

impl From<&ExitError> for CommandError {
    fn from(e: &ExitError) -> Self {
        match e {
            ExitError::Syntax => Self::new(Code::ProxyAddress),
            ExitError::Host => Self::new(Code::ProxyHost),
            ExitError::Port => Self::new(Code::ProxyPort),
            ExitError::Credentials => Self::new(Code::ProxyLogin),
            ExitError::PasswordMissing => Self::new(Code::ProxyPassword),
            ExitError::PasswordTwice => Self::new(Code::PasswordTwice),
            ExitError::SecretMissing(_) | ExitError::SavedUnresolved => Self::new(Code::SecretMissing),
            ExitError::Tor(e) => e.into(),
            ExitError::Ssh(e) => e.into(),
        }
    }
}

impl From<&TorError> for CommandError {
    fn from(e: &TorError) -> Self {
        match e {
            TorError::TooManyBridges { max } => {
                Self::new(Code::TorBridge).with("why", "tooMany").with("max", max)
            }
            TorError::BridgeEmpty => Self::new(Code::TorBridge).with("why", "empty"),
            TorError::BridgeTooLong { max } => {
                Self::new(Code::TorBridge).with("why", "tooLong").with("max", max)
            }
            TorError::BridgeControlChars => Self::new(Code::TorBridge).with("why", "control"),
            TorError::BridgeInvalid => Self::new(Code::TorBridge).with("why", "invalid"),
        }
    }
}

impl From<TorError> for CommandError {
    fn from(e: TorError) -> Self {
        Self::from(&e)
    }
}

/// The file's own words (a line, a key): they point into the file.
impl From<WireGuardError> for CommandError {
    fn from(e: WireGuardError) -> Self {
        Self::new(Code::WireGuard).with("problem", e)
    }
}

/// Reads the line pasted into the proxy form.
#[tauri::command]
pub async fn parse_proxy_line(line: String) -> CommandResult<ProxyLineView> {
    Ok(ProxyLine::parse(&line)?.into())
}

/// Saves the profile's fail-closed exit IP / country lock and pushes it live to
/// a running machine without requiring a restart.
#[tauri::command]
pub async fn set_exit_pin(app: AppHandle, profile_id: String, pin: ExitPin) -> CommandResult<ProfileDetail> {
    off_main::run(app, move |app, shared| {
        let id = views::profile_id(&profile_id)?;
        let profile = shared.core.profile_service().set_exit_pin(&id, pin)?;
        shared.core.runtime.set_exit_pin(&profile.id, &profile.exit_pin)?;
        crate::profiles::changed(app, shared, &profile.id);
        crate::profiles::detail(shared, &profile)
    })
    .await
}

/// Rotates a running Tor profile's circuit isolation token live so new
/// connections use a fresh Tor exit circuit and IP without restarting the VM.
#[tauri::command]
pub async fn new_tor_circuit(app: AppHandle, id: String) -> CommandResult<()> {
    off_main::run(app, move |_, shared| {
        let profile = shared.core.profile(&id)?;
        shared.core.machines().new_tor_circuit(&profile.id)?;
        Ok(())
    })
    .await
}

#[cfg(test)]
#[path = "exits_tests.rs"]
mod tests;
