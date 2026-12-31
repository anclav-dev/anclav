//! Native SSH proxy exit IPC commands, view shapes, and secret resolution
//! (`Exit::Ssh`, ADR 0034). Saved private keys and passphrases are resolved
//! inside Rust and never returned to the `WebView`.

use crate::AppHandle;
use anclav_app::{AppError, ExitFor, ExitKey, ProbeFrom, keyscan_on_server, ssh_exit_probe_from};
use anclav_domain::{
    DEFAULT_SSH_PORT, Exit, Location, ProxyNames, PublicSshExit, Server, ServerHost, SshExit, SshExitError,
    validate_ssh_host, validate_ssh_port,
};
use anclav_net::SshTunnelError;
use serde::Serialize;

use crate::core::Core;
use crate::dialogs;
use crate::error::{Code, CommandError, CommandResult};
use crate::exits::ExitInput;
use crate::off_main;
use crate::servers::server_id;
use crate::ssh_exit_files::{read_pinned_server_host_key, read_ssh_private_key_file};
use crate::views::ExitView;

#[path = "ssh_exit_jump.rs"]
mod jump;
pub use jump::JumpInput;
use jump::resolve_jump;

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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jump: Option<jump::JumpView>,
}

pub use jump::ProbedSshHostKeyView;

/// A private key picked from a file: the token a save sends for it, and the
/// file's name to show. The key itself stays in Rust (`ssh_key_picks`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PickedSshKeyView {
    pub token: String,
    pub label: String,
}

/// Public connection details prefilled from a saved remote server.
/// Never carries a private key: the exit's own key is made when it is saved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerSshPrefillView {
    pub server_id: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub host_key: Option<String>,
    pub fingerprint: Option<String>,
}

const fn names_str(names: ProxyNames) -> &'static str {
    match names {
        ProxyNames::Proxy => "proxy",
        ProxyNames::Host => "host",
    }
}

fn ssh_view(ssh: &PublicSshExit) -> SshExitView {
    SshExitView {
        host: ssh.host.clone(),
        port: ssh.port,
        user: ssh.user.clone(),
        host_key: ssh.host_key.clone(),
        fingerprint: ssh.fingerprint(),
        names: names_str(ssh.names),
        has_passphrase: ssh.has_passphrase,
        jump: ssh.jump.as_deref().map(jump::JumpView::from),
    }
}

pub(crate) fn exit_view(ssh: &PublicSshExit) -> ExitView {
    let names = names_str(ssh.names);
    ExitView {
        kind: "ssh",
        endpoint: Some(ssh.endpoint_label()),
        user: Some(ssh.user.clone()),
        names: Some(names),
        ssh: Some(ssh_view(ssh)),
        ..ExitView::default()
    }
}

const fn ssh_exit_why(err: &SshExitError) -> &'static str {
    match err {
        SshExitError::InvalidJump => "jump",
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

/// Snapshots a profile's full SSH exit (including its private key) before an
/// exit change or deletion so a saved-server tunnel key can be retired after.
pub(crate) fn snapshot_ssh_exit(core: &Core, profile: &anclav_domain::Profile) -> Exit {
    if matches!(profile.exit, anclav_domain::PublicExit::Ssh(_)) {
        core.profile_service()
            .exit_with(profile, &core.proxies)
            .unwrap_or(Exit::None)
    } else {
        Exit::None
    }
}

/// Resolves an [`ExitInput`] with `kind == "ssh"` into a validated [`Exit::Ssh`].
/// An exit through a saved server gets a key made for it and allowed there for
/// tunnels only ([`anclav_app::ServersService::exit_key`]): never the server's
/// login key, which would reach wherever the profile's machine runs.
/// `exit_for`: where the profile's machine runs.
pub(crate) fn resolve_ssh_exit(
    core: Option<&Core>,
    input: &ExitInput,
    current: &Exit,
    exit_for: ExitFor,
) -> CommandResult<Exit> {
    resolve_ssh_exit_with(core, input, current, &|core, server, current| {
        Ok(core.servers().exit_key(&server.id, exit_for, current)?)
    })
}

/// Makes (or keeps) the key of an exit through a saved server (see
/// [`resolve_ssh_exit`]), given the profile's exit now.
type ExitKeyMaker<'a> = &'a dyn Fn(&Core, &Server, &Exit) -> CommandResult<ExitKey>;

fn resolve_ssh_exit_with(
    core: Option<&Core>,
    input: &ExitInput,
    current: &Exit,
    exit_key: ExitKeyMaker<'_>,
) -> CommandResult<Exit> {
    if input.jump.is_some() && input.from_server_id.is_some() {
        return Err(SshExitError::InvalidJump.into());
    }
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
    let picked = crate::ssh_key_picks::picked_key(input.private_key_token.as_ref())?;
    let inline_key = picked
        .as_deref()
        .map(String::as_str)
        .or(input.private_key.as_deref())
        .filter(|k| !k.trim().is_empty());
    let matching_existing = match current {
        Exit::Ssh(existing)
            if existing.host.eq_ignore_ascii_case(host) && existing.port == port && existing.user == user =>
        {
            Some(existing.as_ref())
        }
        _ => None,
    };
    let mut user = user.to_owned();
    let (private_key, reused_existing) = if let Some(key) = inline_key {
        (key.to_owned(), false)
    } else if let (Some(core), Some(srv)) = (core, server.as_ref())
        && srv.host.as_str().eq_ignore_ascii_case(host)
        && srv.port.get() == port
        && srv.user.as_str() == user
    {
        let mut made = exit_key(core, srv, current)?;
        user = std::mem::take(&mut made.user);
        // Taken, not copied: what stays behind is wiped with the key's wrapper.
        (std::mem::take(&mut made.key.0), false)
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
    // The kept server it goes to (picked, or at its address): its own route
    // is then used to reach it, never this computer's address.
    let mut ssh = SshExit::new(host, port, &user, &host_key, names, private_key, passphrase)?;
    if let Some(input) = &input.jump {
        ssh.jump = Some(resolve_jump(core, input, current)?);
        ssh.validate()?;
        return Ok(Exit::Ssh(Box::new(ssh)));
    }
    let kept = match (&server, core) {
        (Some(srv), _) if srv.host.as_str().eq_ignore_ascii_case(host) && srv.port.get() == port => {
            Some(srv.id.clone())
        }
        (_, Some(core)) => {
            let svc = core.servers();
            let pinned =
                |id: &anclav_domain::ServerId| svc.host_key(id).ok().flatten().map(|k| k.fingerprint);
            let all = svc.list()?;
            anclav_app::kept_for(&all, host, port, Some(&ssh.fingerprint()), pinned).map(|s| s.id.clone())
        }
        (_, None) => None,
    };
    let ssh = ssh.at_server(kept);
    Ok(Exit::Ssh(Box::new(ssh)))
}

fn server_prefill(core: &Core, id: &str) -> CommandResult<ServerSshPrefillView> {
    let sid = server_id(id)?;
    let server = core.servers().get(&sid)?;
    let (host_key, fingerprint) = match read_pinned_server_host_key(&core.servers.known_hosts(&sid))? {
        Some((key, fp)) => (Some(key), Some(fp)),
        None => (None, None),
    };
    Ok(ServerSshPrefillView {
        server_id: server.id.to_string(),
        host: server.host.to_string(),
        port: server.port.get(),
        user: server.user.to_string(),
        host_key,
        fingerprint,
    })
}

/// Probe from the machine's location. A local jump uses the tunnel's pinned
/// forward, never a direct keyscan. Entry hops preclude either kind of probe.
#[tauri::command]
pub async fn probe_ssh_exit_host_key(
    app: AppHandle,
    host: String,
    port: u16,
    profile_id: Option<String>,
    server_id: Option<String>,
    jump: Option<JumpInput>,
    supplied_key: Option<String>,
) -> CommandResult<ProbedSshHostKeyView> {
    off_main::run(app, move |_, shared| {
        let host = host.trim();
        validate_ssh_host(host)?;
        validate_ssh_port(port)?;
        let core = &shared.core;
        let profile = profile_id
            .map(|id| {
                core.profile_service()
                    .get(&crate::views::profile_id(&id)?)
                    .map_err(CommandError::from)
            })
            .transpose()?;
        let location = server_id.map_or(Ok(Location::Local), |id| {
            crate::servers::server_id(&id).map(Location::Server)
        })?;
        let from = ssh_exit_probe_from(profile.as_ref(), &location, &core.settings()?.default_entry)?;
        let probed = match (from, jump.as_ref()) {
            (ProbeFrom::ThisComputer, Some(input)) => {
                core.prepare_secrets();
                let saved = profile
                    .as_ref()
                    .map_or(Exit::None, |p| snapshot_ssh_exit(core, p));
                let via = resolve_jump(Some(core), input, &saved)?;
                anclav_net::probe_ssh_host_key_via(host, port, &via).map_err(probe_error)?
            }
            (ProbeFrom::Server(_), Some(_)) => return jump::supplied_key(supplied_key.as_deref()),
            (ProbeFrom::ThisComputer, None) => {
                // A kept server with a route is never dialed from this computer:
                // its pinned key (from its own check) is the one to use.
                let all = core.servers().list()?;
                if let Some(server) = anclav_app::routed_at(&all, host, port) {
                    return Err(CommandError::new(Code::SshExitRouted)
                        .with("server", server.id.as_str())
                        .with("name", server.name.as_str()));
                }
                anclav_net::probe_ssh_host_key(host, port).map_err(probe_error)?
            }
            (ProbeFrom::Server(id), None) => {
                core.prepare_secrets();
                let host = ServerHost::try_from(host).map_err(|e| CommandError::from(AppError::from(e)))?;
                let out = keyscan_on_server(&core.servers, &core.vault, &*core.remote, &id, &host, port)?;
                anclav_net::host_key_from_keyscan(&out).map_err(probe_error)?
            }
        };
        Ok(ProbedSshHostKeyView {
            key_type: probed.key_type,
            host_key: probed.host_key,
            fingerprint: probed.fingerprint,
        })
    })
    .await
}

/// Opens a native file dialog to pick an SSH private key, validates it with the
/// `MAX_SSH_PRIVATE_KEY_BYTES` cap and keeps it in Rust; the page gets a token
/// and the file's name (or `None` if cancelled), never the key.
#[tauri::command]
pub async fn pick_ssh_exit_key_file(app: AppHandle) -> CommandResult<Option<PickedSshKeyView>> {
    let Some(path) = dialogs::pick_file(&app, "SSH private key", &[]).await else {
        return Ok(None);
    };
    off_main::run(app, move |_, _| {
        let key = read_ssh_private_key_file(&path)?;
        let label = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        Ok(Some(PickedSshKeyView {
            token: crate::ssh_key_picks::remember(key),
            label,
        }))
    })
    .await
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
