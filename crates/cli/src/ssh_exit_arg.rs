//! CLI and MCP resolution for native SSH dynamic `SOCKS5` exits (`Exit::Ssh`, ADR 0034).
//!
//! Reads private keys and passphrases with `O_NOFOLLOW | O_NONBLOCK` and strict size caps,
//! zeroizes secret buffers on drop/error, resolves saved remote servers inside Rust so
//! Keychain keys never cross CLI stdout/stderr or MCP payloads, and enforces explicit
//! host-key confirmation (never silent `TOFU`).

use std::io::{self, BufRead, IsTerminal, Read, Write};
use std::path::Path;

use anclav_app::{ExitFor, ExitKey};
use anclav_domain::{
    Exit, MAX_SSH_PASSPHRASE_BYTES, MAX_SSH_PRIVATE_KEY_BYTES, ProxyNames, Server, ServerId, SshExit,
    parse_ssh_exit_url, validate_ssh_host_key, validate_ssh_passphrase, validate_ssh_private_key,
};
use anclav_net::ProbedHostKey;
use anyhow::{Context, Result, bail};
use zeroize::{Zeroize as _, Zeroizing};

use crate::ctx::Ctx;
use crate::safe_file::open_regular_file_nofollow;

#[path = "ssh_exit_jump.rs"]
mod jump;
#[path = "ssh_exit_probe.rs"]
mod probe;
pub(crate) use probe::{ProbeFor, probe_where_it_leaves};

/// Options for resolving an `Exit::Ssh` from CLI flags or MCP arguments.
pub(crate) struct SshExitResolve<'a> {
    pub(crate) endpoint_override: Option<(String, String, u16)>,
    pub(crate) jump: Option<Box<anclav_domain::SshJumpHost>>,
    pub(crate) ssh_server: Option<&'a str>,
    pub(crate) ssh_key: Option<&'a Path>,
    pub(crate) ssh_passphrase_file: Option<&'a Path>,
    pub(crate) ssh_host_key: Option<&'a str>,
    pub(crate) trust_host_key: bool,
    pub(crate) names: ProxyNames,
    pub(crate) interactive: bool,
    /// Which profile the exit is for.
    pub(crate) for_profile: ForProfile<'a>,
    /// Makes the key of an exit through `ssh_server` ([`server_exit_key`]).
    pub(crate) exit_key: ExitKeyMaker<'a>,
    /// Whose exit this is, for probing the host key from where its tunnel will
    /// connect; `None` for a server's own route (probed from here).
    pub(crate) probe_for: Option<ProbeFor>,
}

/// The profile an exit is for: where its machine runs and its exit now.
#[derive(Clone, Copy)]
pub(crate) struct ForProfile<'a> {
    pub(crate) exit_for: ExitFor,
    pub(crate) current: &'a Exit,
}

impl ForProfile<'_> {
    /// A new profile (or a server's route) on this computer.
    pub(crate) const HERE: ForProfile<'static> = ForProfile {
        exit_for: ExitFor::ThisComputer,
        current: &Exit::None,
    };
}

/// Makes (or keeps) the key of an SSH exit through a saved server.
pub(crate) type ExitKeyMaker<'a> = &'a dyn Fn(&Ctx, &Server, ForProfile<'_>) -> Result<ExitKey>;

/// An exit through a saved server gets a key made for it and allowed there for
/// tunnels only, never the server's login key: a profile's exit secrets go
/// wherever its machine runs, another server included.
pub(crate) fn server_exit_key(ctx: &Ctx, server: &Server, profile: ForProfile<'_>) -> Result<ExitKey> {
    Ok(ctx
        .servers_service()
        .exit_key(&server.id, profile.exit_for, profile.current)?)
}

/// Returns whether an `--exit` value uses the `ssh://` scheme.
pub(crate) fn is_ssh_exit_url(url: &str) -> bool {
    url.trim()
        .split_once("://")
        .is_some_and(|(scheme, _)| scheme.eq_ignore_ascii_case("ssh"))
}

/// Resolves an `Exit::Ssh` from CLI [`super::ExitArgs`] for `for_profile`.
pub(crate) fn resolve_cli_ssh_exit(
    args: &super::ExitArgs,
    ctx: Option<&Ctx>,
    names: ProxyNames,
    for_profile: ForProfile<'_>,
    probe_for: Option<ProbeFor>,
) -> Result<Exit> {
    if args.password_file.is_some() {
        bail!("--password-file is for HTTP/SOCKS5 proxy exits; use --ssh-passphrase-file for SSH exits");
    }
    if !args.tor_bridge.is_empty() {
        bail!("--tor-bridge is only for Tor exits");
    }
    let endpoint_override = match args.exit.as_deref() {
        Some(url) if is_ssh_exit_url(url) => Some(parse_ssh_exit_url(url)?),
        Some(_) => bail!("--ssh-server can only be used standalone or with --exit ssh://user@host[:port]"),
        None => None,
    };
    let mut opts = SshExitResolve {
        jump: None,
        endpoint_override,
        ssh_server: args.ssh_server.as_deref(),
        ssh_key: args.ssh_key.as_deref(),
        ssh_passphrase_file: args.ssh_passphrase_file.as_deref(),
        ssh_host_key: args.ssh_host_key.as_deref(),
        trust_host_key: args.trust_host_key,
        names,
        interactive: true,
        for_profile,
        exit_key: &server_exit_key,
        probe_for,
    };
    opts.jump = jump::resolve(&args.jump, ctx, &opts)?;
    resolve_ssh_exit(ctx, &opts)
}

/// Resolves an [`Exit::Ssh`] from explicit parameters or a saved remote server.
pub(crate) fn resolve_ssh_exit(ctx: Option<&Ctx>, opts: &SshExitResolve<'_>) -> Result<Exit> {
    let (user, host, port, mut private_key, pinned_host_key) = if let Some(raw_sid) = opts.ssh_server {
        resolve_from_saved_server(ctx, raw_sid, opts)?
    } else {
        let Some((user, host, port)) = opts.endpoint_override.clone() else {
            bail!("SSH exit requires ssh://user@host[:port] or --ssh-server <server-id>");
        };
        let Some(key_path) = opts.ssh_key else {
            if opts.interactive {
                bail!(
                    "SSH exit requires --ssh-key <path> (or --ssh-server <server-id> to reuse a saved server)"
                );
            }
            bail!("ssh_key_file is required for SSH exits unless ssh_server is provided");
        };
        let key = read_private_key_file(key_path)?;
        (user, host, port, key, None)
    };

    let mut passphrase = match opts.ssh_passphrase_file {
        Some(path) => read_passphrase_file(path)?,
        None => None,
    };

    let host_key = resolve_host_key(ctx, &host, port, opts, pinned_host_key.as_deref())?;
    let key_owned = std::mem::take(&mut *private_key);
    let pass_owned = passphrase.take().map(|mut p| std::mem::take(&mut *p));
    let mut ssh = SshExit::new(&host, port, &user, &host_key, opts.names, key_owned, pass_owned)?;
    if let Some(jump) = &opts.jump {
        ssh.jump = Some(jump.clone());
        ssh.validate()?;
        return Ok(Exit::Ssh(Box::new(ssh)));
    }
    // The kept server it goes to (at its address, its pinned key the exit's):
    // the machine's link then reaches it the way it is kept.
    let server = match ctx {
        Some(ctx) => {
            let svc = ctx.servers_service();
            let pinned = |id: &ServerId| svc.host_key(id).ok().flatten().map(|k| k.fingerprint);
            let all = svc.list()?;
            anclav_app::kept_for(&all, &host, port, Some(&ssh.fingerprint()), pinned).map(|s| s.id.clone())
        }
        None => None,
    };
    let ssh = ssh.at_server(server);
    Ok(Exit::Ssh(Box::new(ssh)))
}

type SavedServerResolved = (String, String, u16, Zeroizing<String>, Option<String>);

fn resolve_from_saved_server(
    ctx: Option<&Ctx>,
    raw_sid: &str,
    opts: &SshExitResolve<'_>,
) -> Result<SavedServerResolved> {
    let Some(ctx) = ctx else {
        bail!("--ssh-server requires an anclav context");
    };
    let sid = ServerId::try_from(raw_sid)?;
    let server = ctx.servers_service().get(&sid)?;
    let (user, host, port) = opts.endpoint_override.clone().unwrap_or_else(|| {
        (
            server.user.as_str().to_owned(),
            server.host.as_str().to_owned(),
            server.port.get(),
        )
    });
    let same_endpoint = host.eq_ignore_ascii_case(server.host.as_str()) && port == server.port.get();
    if opts.ssh_key.is_none() && !(same_endpoint && user == server.user.as_str()) {
        bail!(
            "an exit's own key is allowed on saved server '{}' as {} only; to reach {user}@{host}:{port} \
             pass --ssh-key",
            server.id,
            server.user
        );
    }
    let pinned_host_key = if same_endpoint {
        read_server_pinned_host_key(&ctx.servers.known_hosts(&server.id))?
    } else {
        None
    };
    // The host key is settled before the server is asked to allow a key.
    let host_key = resolve_host_key(Some(ctx), &host, port, opts, pinned_host_key.as_deref())?;
    if let Some(path) = opts.ssh_key {
        return Ok((user, host, port, read_private_key_file(path)?, Some(host_key)));
    }
    if opts.interactive {
        ctx.prepare_secrets();
    } else {
        ctx.prepare_secrets_noninteractive()?;
    }
    // The key's own user: the tunnel-only one, or the login for a profile here.
    let mut made = (opts.exit_key)(ctx, &server, opts.for_profile)?;
    let key = Zeroizing::new(std::mem::take(&mut made.key.0));
    Ok((made.user, host, port, key, Some(host_key)))
}

fn resolve_host_key(
    ctx: Option<&Ctx>,
    host: &str,
    port: u16,
    opts: &SshExitResolve<'_>,
    pinned_host_key: Option<&str>,
) -> Result<String> {
    if let Some(explicit) = opts.ssh_host_key {
        let (canonical, _) = validate_ssh_host_key(explicit)?;
        return Ok(canonical);
    }
    if let Some(pinned) = pinned_host_key {
        let (canonical, _) = validate_ssh_host_key(pinned)?;
        return Ok(canonical);
    }
    if !opts.interactive {
        if let Some(sid) = opts.ssh_server {
            bail!(
                "saved server '{sid}' has no pinned host key for {host}:{port}; the person checks the server \
                 in the app (or runs 'anclav server check {sid}') first"
            );
        }
        bail!(
            "an SSH exit set without a person at the keyboard needs its host key: pass --ssh-host-key \
             or a saved server"
        );
    }
    let probed = if let Some(jump) = &opts.jump {
        if !matches!(
            probe::probe_origin(ctx, opts.probe_for.as_ref())?,
            anclav_app::ProbeFrom::ThisComputer
        ) {
            bail!("provide --ssh-host-key for a remote profile with an SSH jump host");
        }
        anclav_net::probe_ssh_host_key_via(host, port, jump)?
    } else {
        probe_where_it_leaves(ctx, opts.probe_for.as_ref(), host, port)?
    };
    let stdin = io::stdin();
    let is_tty = stdin.is_terminal();
    confirm_probed_host_key(
        host,
        port,
        &probed,
        opts.trust_host_key,
        is_tty,
        stdin.lock(),
        io::stderr().lock(),
    )
}

/// Prints a probed SSH host key fingerprint and requires either explicit `--trust-host-key`
/// or an interactive `y`/`yes` confirmation on a TTY (never auto-trusts silently).
pub(crate) fn confirm_probed_host_key<R: BufRead, W: Write>(
    host: &str,
    port: u16,
    probed: &ProbedHostKey,
    trust_flag: bool,
    is_tty: bool,
    mut reader: R,
    mut err_out: W,
) -> Result<String> {
    let (canonical, fingerprint) = validate_ssh_host_key(&probed.host_key)?;
    if trust_flag {
        writeln!(
            err_out,
            "Trusting SSH host key for {host}:{port} ({} {fingerprint})",
            probed.key_type
        )?;
        return Ok(canonical);
    }
    writeln!(err_out, "SSH host key for {host}:{port}:")?;
    writeln!(err_out, "  type        {}", probed.key_type)?;
    writeln!(err_out, "  fingerprint {fingerprint}")?;
    if !is_tty {
        bail!(
            "refusing to trust SSH host key non-interactively; verify the fingerprint above and re-run \
             with --ssh-host-key \"{canonical}\" or --trust-host-key"
        );
    }
    write!(err_out, "Trust this host key? [y/N] ")?;
    err_out.flush()?;
    let mut answer = String::new();
    reader.read_line(&mut answer)?;
    let trimmed = answer.trim();
    if trimmed.eq_ignore_ascii_case("y") || trimmed.eq_ignore_ascii_case("yes") {
        Ok(canonical)
    } else {
        bail!("SSH host key was not trusted")
    }
}

/// Reads an `OpenSSH` or PEM private key from a regular non-symlink file (`<= 64 KiB`).
pub(crate) fn read_private_key_file(path: &Path) -> Result<Zeroizing<String>> {
    let (file, len) = open_regular_file_nofollow(path, "read SSH private key")?;
    let max_u64 = u64::try_from(MAX_SSH_PRIVATE_KEY_BYTES).unwrap_or(u64::MAX);
    if len > max_u64 {
        bail!("SSH private key file exceeds {MAX_SSH_PRIVATE_KEY_BYTES} bytes");
    }
    let mut bytes = Zeroizing::new(Vec::new());
    file.take(max_u64.saturating_add(1))
        .read_to_end(&mut bytes)
        .with_context(|| format!("read SSH private key {}", path.display()))?;
    if bytes.len() > MAX_SSH_PRIVATE_KEY_BYTES {
        bail!("SSH private key file exceeds {MAX_SSH_PRIVATE_KEY_BYTES} bytes");
    }
    let raw = std::mem::take(&mut *bytes);
    let text = match String::from_utf8(raw) {
        Ok(s) => Zeroizing::new(s),
        Err(err) => {
            let mut bad = err.into_bytes();
            bad.zeroize();
            bail!("SSH private key file is not valid UTF-8");
        }
    };
    validate_ssh_private_key(&text)?;
    Ok(text)
}

/// Reads an optional SSH key passphrase from a regular non-symlink file, trimming trailing `\r\n`.
pub(crate) fn read_passphrase_file(path: &Path) -> Result<Option<Zeroizing<String>>> {
    let (file, len) = open_regular_file_nofollow(path, "read SSH passphrase")?;
    let max_disk = MAX_SSH_PASSPHRASE_BYTES.saturating_add(2);
    let max_u64 = u64::try_from(max_disk).unwrap_or(u64::MAX);
    if len > max_u64 {
        bail!("SSH passphrase file exceeds {MAX_SSH_PASSPHRASE_BYTES} bytes");
    }
    let mut bytes = Zeroizing::new(Vec::new());
    file.take(max_u64.saturating_add(1))
        .read_to_end(&mut bytes)
        .with_context(|| format!("read SSH passphrase {}", path.display()))?;
    if bytes.len() > max_disk {
        bail!("SSH passphrase file exceeds {MAX_SSH_PASSPHRASE_BYTES} bytes");
    }
    let raw = std::mem::take(&mut *bytes);
    let mut text = match String::from_utf8(raw) {
        Ok(s) => Zeroizing::new(s),
        Err(err) => {
            let mut bad = err.into_bytes();
            bad.zeroize();
            bail!("SSH passphrase file is not valid UTF-8");
        }
    };
    while text.ends_with('\n') || text.ends_with('\r') {
        text.pop();
    }
    if text.is_empty() {
        return Ok(None);
    }
    validate_ssh_passphrase(&text)?;
    Ok(Some(text))
}

/// Reads the first pinned `<key-type> <base64>` host key from a saved server's `known_hosts` file.
pub(crate) fn read_server_pinned_host_key(known_hosts: &Path) -> Result<Option<String>> {
    let text = match std::fs::read_to_string(known_hosts) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("read {}", known_hosts.display())),
    };
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('@') {
            continue;
        }
        let mut words = trimmed.split_ascii_whitespace();
        let (Some(_host), Some(key_type), Some(b64)) = (words.next(), words.next(), words.next()) else {
            continue;
        };
        let candidate = format!("{key_type} {b64}");
        if let Ok((canonical, _)) = validate_ssh_host_key(&candidate) {
            return Ok(Some(canonical));
        }
    }
    Ok(None)
}

#[cfg(test)]
#[path = "ssh_exit_arg_tests.rs"]
mod tests;
