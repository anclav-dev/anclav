//! A network exit as the page sends it. The page never holds a saved password: an
//! empty password field keeps the one stored for the same proxy user.

use std::fmt;

use crate::AppHandle;
use anclav_app::{ExitFor, MachineRuntime};
use anclav_domain::{
    Credentials, Exit, ExitError, ExitPin, ParsedProxy, Proxy, ProxyKind, ProxyLine, ProxyLineError,
    ProxyNames, TorConfig, TorError, WireGuardError,
};
use serde::{Deserialize, Serialize};

use crate::core::Core;
use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;
use crate::proxy_views::parse_endpoint;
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
            .field(
                "private_key_token",
                &self.private_key_token.as_ref().map(|_| "[redacted]"),
            )
            .field("passphrase", &self.passphrase.as_ref().map(|_| "[redacted]"))
            .field("clear_passphrase", &self.clear_passphrase)
            .field("from_server_id", &self.from_server_id)
            .field("jump", &self.jump.is_some())
            .finish()
    }
}

fn non_empty(s: Option<&String>) -> Option<&str> {
    s.map(|s| s.trim()).filter(|s| !s.is_empty())
}

/// The password saved for `user` on the profile's current proxy, if any.
fn saved_password<'a>(current: &'a Exit, user: &str) -> Option<&'a str> {
    match current {
        Exit::Http(p) | Exit::Socks5(p) => p.auth().filter(|c| c.user == user).map(|c| c.password.as_str()),
        _ => None,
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
        let text = non_empty(input.endpoint.as_ref()).ok_or_else(|| CommandError::new(Code::ProxyAddress))?;
        let (host, port) = parse_endpoint(text)?;
        let auth = match non_empty(input.user.as_ref()) {
            None => None,
            Some(user) => {
                let password = match non_empty(input.password.as_ref()) {
                    Some(p) => p.to_owned(),
                    None => saved_password(current, user)
                        .ok_or_else(|| CommandError::new(Code::ProxyPassword))?
                        .to_owned(),
                };
                Some(Credentials {
                    user: user.to_owned(),
                    password,
                })
            }
        };
        let names = match input.names.as_deref() {
            Some("host") => ProxyNames::Host,
            _ => ProxyNames::Proxy,
        };
        Ok(Proxy::new(&host, port, auth)?.with_names(names))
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
mod tests {
    use super::*;
    use crate::error::ErrorKind;

    fn socks(endpoint: &str, user: Option<&str>, password: Option<&str>) -> ExitInput {
        ExitInput {
            kind: "socks5".into(),
            endpoint: Some(endpoint.into()),
            user: user.map(Into::into),
            password: password.map(Into::into),
            ..ExitInput::default()
        }
    }

    #[test]
    fn an_empty_password_keeps_the_saved_one_for_the_same_user_only() {
        let saved: Exit = "socks5://alice:s3cret@proxy.example:1080".parse().unwrap();
        let moved = exit_from(&socks("other.example:1081", Some("alice"), Some("")), &saved).unwrap();
        let Exit::Socks5(p) = moved else {
            unreachable!("a SOCKS5 exit")
        };
        assert_eq!(p.auth().unwrap().password, "s3cret");
        assert_eq!((p.host(), p.port()), ("other.example", 1081));
        let err = exit_from(&socks("proxy.example:1080", Some("bob"), None), &saved).unwrap_err();
        assert_eq!(err.kind, ErrorKind::Invalid);
        let new = exit_from(&socks("proxy.example:1080", Some("bob"), Some("pw")), &saved).unwrap();
        assert_ne!(new, saved);
    }

    #[test]
    fn a_pasted_line_fills_the_form_and_a_bad_one_gets_its_reason() {
        let view = ProxyLineView::from(ProxyLine::parse("socks5://u%40x:pw@[::1]:9050\n").unwrap());
        assert_eq!(
            serde_json::to_value(&view).unwrap(),
            serde_json::json!({"kind": "socks5", "endpoint": "[::1]:9050", "user": "u@x", "password": "pw"})
        );
        assert!(!format!("{view:?}").contains("\"pw\""));
        let bare = ProxyLineView::from(ProxyLine::parse("1.2.3.4:80").unwrap());
        assert_eq!(
            serde_json::to_value(&bare).unwrap()["kind"],
            serde_json::Value::Null
        );
        for (line, code) in [
            ("https://1.2.3.4:443", Code::ProxyLine),
            ("1.2.3.4:99999", Code::ProxyPort),
            ("bad host:1", Code::ProxyHost),
            (":p@1.2.3.4:80", Code::ProxyLogin),
        ] {
            let err = CommandError::from(ProxyLine::parse(line).unwrap_err());
            assert_eq!(err.code, code, "{line}");
        }
    }

    #[test]
    fn a_number_that_is_no_port_is_told_as_the_port() {
        let saved = Exit::None;
        for (endpoint, code) in [
            ("proxy.example:99999", Code::ProxyPort),
            ("proxy.example:0", Code::ProxyPort),
            ("proxy.example:http", Code::ProxyAddress),
        ] {
            let err = exit_from(&socks(endpoint, None, None), &saved).unwrap_err();
            assert_eq!(err.code, code, "{endpoint}");
        }
    }

    #[test]
    fn addresses_are_checked_and_names_follow_the_choice() {
        let none = Exit::None;
        assert!(exit_from(&socks("proxy.example", None, None), &none).is_err());
        assert!(exit_from(&socks("bad host:1", None, None), &none).is_err());
        let mut v6 = socks("[::1]:9050", None, None);
        v6.names = Some("host".into());
        let Exit::Socks5(p) = exit_from(&v6, &none).unwrap() else {
            unreachable!("a SOCKS5 exit")
        };
        assert_eq!((p.host(), p.names()), ("::1", ProxyNames::Host));
        let system = ExitInput {
            kind: "system".into(),
            ..ExitInput::default()
        };
        assert_eq!(exit_from(&system, &none).unwrap(), Exit::System);
    }

    #[test]
    fn exit_input_debug_redacts_password() {
        let with_pw = socks("proxy.example:1080", Some("alice"), Some("super-secret-pw"));
        let formatted = format!("{with_pw:?}");
        assert!(!formatted.contains("super-secret-pw"), "{formatted}");
        assert!(formatted.contains("[redacted]"), "{formatted}");
        let without_pw = socks("proxy.example:1080", Some("alice"), None);
        let formatted_none = format!("{without_pw:?}");
        assert!(formatted_none.contains("password: None"), "{formatted_none}");
    }
}
