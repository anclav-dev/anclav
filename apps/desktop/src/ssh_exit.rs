//! Native SSH proxy exit IPC commands, view shapes, and secret resolution
//! (`Exit::Ssh`, ADR 0034). Saved private keys and passphrases are resolved
//! inside Rust and never returned to the `WebView`.

use std::io::Read as _;
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};

use anclav_app::{AppError, ServerVault};
use anclav_domain::{
    DEFAULT_SSH_PORT, Exit, MAX_SSH_PRIVATE_KEY_BYTES, ProxyNames, PublicSshExit, Server, ServerKey, SshExit,
    SshExitError, validate_ssh_host, validate_ssh_host_key, validate_ssh_port, validate_ssh_private_key,
};
use anclav_net::SshTunnelError;
use serde::Serialize;
use tauri::AppHandle;
use zeroize::Zeroizing;

use crate::core::Core;
use crate::dialogs;
use crate::error::{Code, CommandError, CommandResult};
use crate::exits::ExitInput;
use crate::off_main;
use crate::servers::server_id;
use crate::views::ExitView;

/// Never blocks on a FIFO. Symlinks are followed on purpose: the person picks
/// the file, and dotfile managers often link `~/.ssh` keys. `libc` is linked on
/// macOS only; `O_NONBLOCK` is `0o4000` on Linux x86_64 and arm64.
#[cfg(target_os = "macos")]
const OPEN_NONBLOCK: i32 = libc::O_NONBLOCK;
#[cfg(all(unix, not(target_os = "macos")))]
const OPEN_NONBLOCK: i32 = 0o4000;

/// Public SSH proxy exit metadata serialized inside [`ExitView`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshExitView {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub host_key: String,
    pub fingerprint: String,
    pub names: &'static str,
    pub has_passphrase: bool,
}

/// Host key returned by [`probe_ssh_exit_host_key`] for explicit TOFU confirmation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbedSshHostKeyView {
    pub key_type: String,
    pub host_key: String,
    pub fingerprint: String,
}

/// Public connection details prefilled from a saved remote server.
/// Never carries the server's private key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerSshPrefillView {
    pub server_id: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub host_key: Option<String>,
    pub fingerprint: Option<String>,
    pub key_source_label: String,
}

const fn names_str(names: ProxyNames) -> &'static str {
    match names {
        ProxyNames::Proxy => "proxy",
        ProxyNames::Host => "host",
    }
}

pub(crate) fn exit_view(ssh: &PublicSshExit) -> ExitView {
    let names = names_str(ssh.names);
    ExitView {
        kind: "ssh",
        endpoint: Some(ssh.endpoint_label()),
        user: Some(ssh.user.clone()),
        names: Some(names),
        ssh: Some(SshExitView {
            host: ssh.host.clone(),
            port: ssh.port,
            user: ssh.user.clone(),
            host_key: ssh.host_key.clone(),
            fingerprint: ssh.fingerprint(),
            names,
            has_passphrase: ssh.has_passphrase,
        }),
        ..ExitView::default()
    }
}

const fn ssh_exit_why(err: &SshExitError) -> &'static str {
    match err {
        SshExitError::InvalidHost => "host",
        SshExitError::InvalidPort => "port",
        SshExitError::InvalidUser => "user",
        SshExitError::InvalidHostKey => "hostKey",
        SshExitError::InvalidPrivateKey => "privateKey",
        SshExitError::InvalidPassphrase => "passphrase",
        SshExitError::InvalidUrl => "url",
    }
}

impl From<&SshExitError> for CommandError {
    fn from(err: &SshExitError) -> Self {
        Self::new(Code::SshExit).with("why", ssh_exit_why(err))
    }
}

impl From<SshExitError> for CommandError {
    fn from(err: SshExitError) -> Self {
        Self::from(&err)
    }
}

fn probe_error(err: SshTunnelError) -> CommandError {
    match err {
        SshTunnelError::InvalidConfig(detail) => CommandError::new(Code::SshExit)
            .with("why", "host")
            .detail(detail),
        SshTunnelError::KeyscanFailed(detail) => CommandError::new(Code::SshExit)
            .with("why", "keyscan")
            .detail(detail),
        SshTunnelError::InvalidHostKey(detail) => CommandError::new(Code::SshExit)
            .with("why", "hostKey")
            .detail(detail),
        other => CommandError::failed(other),
    }
}

fn non_empty(s: Option<&String>) -> Option<&str> {
    s.map(String::as_str).map(str::trim).filter(|v| !v.is_empty())
}

/// Reads a regular private-key file non-blockingly with the `MAX_SSH_PRIVATE_KEY_BYTES`
/// cap and validates its PEM/`OpenSSH` markers.
fn read_ssh_private_key_file(path: &Path) -> CommandResult<String> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    options.custom_flags(OPEN_NONBLOCK);
    let file = options.open(path)?;
    if !file.metadata()?.file_type().is_file() {
        return Err(CommandError::from(&SshExitError::InvalidPrivateKey));
    }
    let mut bytes = Zeroizing::new(Vec::new());
    file.take(MAX_SSH_PRIVATE_KEY_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_SSH_PRIVATE_KEY_BYTES {
        return Err(CommandError::from(&SshExitError::InvalidPrivateKey));
    }
    let raw = std::mem::take(&mut *bytes);
    let text = match String::from_utf8(raw) {
        Ok(s) => s,
        Err(e) => {
            let _ = Zeroizing::new(e.into_bytes());
            return Err(CommandError::from(&SshExitError::InvalidPrivateKey));
        }
    };
    if let Err(err) = validate_ssh_private_key(&text) {
        let _ = Zeroizing::new(text);
        return Err(CommandError::from(&err));
    }
    Ok(text)
}

/// Extracts the first valid `<key-type> <base64>` host key and `SHA256` fingerprint
/// from a server's pinned `known_hosts` file.
fn read_pinned_server_host_key(known_hosts: &Path) -> CommandResult<Option<(String, String)>> {
    let text = match std::fs::read_to_string(known_hosts) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(CommandError::failed(e)),
    };
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('@') {
            continue;
        }
        let mut words = trimmed.split_ascii_whitespace();
        let (Some(_host), Some(key_type), Some(blob)) = (words.next(), words.next(), words.next()) else {
            continue;
        };
        let candidate = format!("{key_type} {blob}");
        if let Ok((canonical, fingerprint)) = validate_ssh_host_key(&candidate) {
            return Ok(Some((canonical, fingerprint)));
        }
    }
    Ok(None)
}

fn resolve_server_private_key(core: &Core, server: &Server, home: Option<&Path>) -> CommandResult<String> {
    match &server.key {
        ServerKey::Own(name) => {
            let home_dir = home
                .map(Path::to_path_buf)
                .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
                .ok_or_else(|| CommandError::from(&SshExitError::InvalidPrivateKey))?;
            read_ssh_private_key_file(&home_dir.join(".ssh").join(name.as_str()))
        }
        ServerKey::Keychain(_) => {
            let secrets = ServerVault::get(&*core.vault, &server.id)
                .map_err(|err| CommandError::from(AppError::at("read the server's secrets", err)))?;
            let key = secrets
                .key
                .map(|k| k.0)
                .ok_or_else(|| CommandError::new(Code::SecretMissing))?;
            if let Err(err) = validate_ssh_private_key(&key) {
                let _ = Zeroizing::new(key);
                return Err(CommandError::from(&err));
            }
            Ok(key)
        }
    }
}

/// Resolves an [`ExitInput`] with `kind == "ssh"` into a validated [`Exit::Ssh`].
pub(crate) fn resolve_ssh_exit(
    core: Option<&Core>,
    input: &ExitInput,
    current: &Exit,
) -> CommandResult<Exit> {
    resolve_ssh_exit_with_home(core, None, input, current)
}

fn resolve_ssh_exit_with_home(
    core: Option<&Core>,
    home: Option<&Path>,
    input: &ExitInput,
    current: &Exit,
) -> CommandResult<Exit> {
    let server = match non_empty(input.from_server_id.as_ref()) {
        Some(id) => {
            let core = core.ok_or_else(|| CommandError::internal("fromServerId requires core context"))?;
            let sid = server_id(id)?;
            Some(core.servers().get(&sid)?)
        }
        None => None,
    };
    let host = non_empty(input.host.as_ref())
        .or_else(|| server.as_ref().map(|s| s.host.as_str()))
        .ok_or_else(|| CommandError::from(&SshExitError::InvalidHost))?;
    let port = input
        .port
        .or_else(|| server.as_ref().map(|s| s.port.get()))
        .unwrap_or(DEFAULT_SSH_PORT);
    let user = non_empty(input.user.as_ref())
        .or_else(|| server.as_ref().map(|s| s.user.as_str()))
        .ok_or_else(|| CommandError::from(&SshExitError::InvalidUser))?;
    let host_key = if let Some(key) = non_empty(input.host_key.as_ref()) {
        key.to_owned()
    } else if let (Some(core), Some(srv)) = (core, server.as_ref())
        && srv.host.as_str().eq_ignore_ascii_case(host)
        && srv.port.get() == port
        && let Some((pinned, _)) = read_pinned_server_host_key(&core.servers.known_hosts(&srv.id))?
    {
        pinned
    } else {
        return Err(CommandError::from(&SshExitError::InvalidHostKey));
    };
    let inline_key = input.private_key.as_deref().filter(|k| !k.trim().is_empty());
    let matching_existing = match current {
        Exit::Ssh(existing)
            if existing.host.eq_ignore_ascii_case(host) && existing.port == port && existing.user == user =>
        {
            Some(existing.as_ref())
        }
        _ => None,
    };
    let (private_key, reused_existing) = if let Some(key) = inline_key {
        (key.to_owned(), false)
    } else if let (Some(core), Some(srv)) = (core, server.as_ref()) {
        (resolve_server_private_key(core, srv, home)?, false)
    } else if let Some(existing) = matching_existing {
        (existing.private_key.clone(), true)
    } else {
        return Err(CommandError::from(&SshExitError::InvalidPrivateKey));
    };
    let passphrase = if input.clear_passphrase {
        None
    } else if let Some(pass) = input.passphrase.as_deref().filter(|p| !p.is_empty()) {
        Some(pass.to_owned())
    } else if reused_existing {
        matching_existing.and_then(|e| e.passphrase.clone())
    } else {
        None
    };
    let names = match input.names.as_deref() {
        Some("host") => ProxyNames::Host,
        _ => ProxyNames::Proxy,
    };
    let ssh = SshExit::new(host, port, user, &host_key, names, private_key, passphrase)?;
    Ok(Exit::Ssh(Box::new(ssh)))
}

fn server_prefill(core: &Core, id: &str) -> CommandResult<ServerSshPrefillView> {
    let sid = server_id(id)?;
    let server = core.servers().get(&sid)?;
    let (host_key, fingerprint) = match read_pinned_server_host_key(&core.servers.known_hosts(&sid))? {
        Some((key, fp)) => (Some(key), Some(fp)),
        None => (None, None),
    };
    let key_source_label = match &server.key {
        ServerKey::Own(name) => format!("~/.ssh/{name}"),
        ServerKey::Keychain(_) => "Keychain".to_owned(),
    };
    Ok(ServerSshPrefillView {
        server_id: server.id.to_string(),
        host: server.host.to_string(),
        port: server.port.get(),
        user: server.user.to_string(),
        host_key,
        fingerprint,
        key_source_label,
    })
}

/// Probes an SSH server's public host key via `ssh-keyscan` off the main thread.
#[tauri::command]
pub async fn probe_ssh_exit_host_key(
    app: AppHandle,
    host: String,
    port: u16,
) -> CommandResult<ProbedSshHostKeyView> {
    off_main::run(app, move |_, _| {
        let host = host.trim();
        validate_ssh_host(host)?;
        validate_ssh_port(port)?;
        let probed = anclav_net::probe_ssh_host_key(host, port).map_err(probe_error)?;
        Ok(ProbedSshHostKeyView {
            key_type: probed.key_type,
            host_key: probed.host_key,
            fingerprint: probed.fingerprint,
        })
    })
    .await
}

/// Opens a native file dialog to pick an SSH private key, validates it with the
/// `MAX_SSH_PRIVATE_KEY_BYTES` cap, and returns its contents (or `None` if cancelled).
#[tauri::command]
pub async fn pick_ssh_exit_key_file(app: AppHandle) -> CommandResult<Option<String>> {
    let Some(path) = dialogs::pick_file(&app, "SSH private key", &[]).await else {
        return Ok(None);
    };
    off_main::run(app, move |_, _| read_ssh_private_key_file(&path).map(Some)).await
}

/// Loads public SSH connection details and any pinned host key for a saved server
/// without ever returning its private key to the `WebView`.
#[tauri::command]
pub async fn server_ssh_exit_prefill(
    app: AppHandle,
    server_id: String,
) -> CommandResult<ServerSshPrefillView> {
    off_main::run(app, move |_, shared| server_prefill(&shared.core, &server_id)).await
}

#[cfg(test)]
#[path = "ssh_exit_tests.rs"]
mod tests;
