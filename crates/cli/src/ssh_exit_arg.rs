//! CLI and MCP resolution for native SSH dynamic `SOCKS5` exits (`Exit::Ssh`, ADR 0034).
//!
//! Reads private keys and passphrases with `O_NOFOLLOW | O_NONBLOCK` and strict size caps,
//! zeroizes secret buffers on drop/error, resolves saved remote servers inside Rust so
//! Keychain keys never cross CLI stdout/stderr or MCP payloads, and enforces explicit
//! host-key confirmation (never silent `TOFU`).

use std::io::{self, BufRead, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};

use anclav_app::ServerVault;
use anclav_domain::{
    Exit, KeyName, MAX_SSH_PASSPHRASE_BYTES, MAX_SSH_PRIVATE_KEY_BYTES, ProxyNames, Server, ServerId,
    ServerKey, SshExit, parse_ssh_exit_url, validate_ssh_host_key, validate_ssh_passphrase,
    validate_ssh_private_key,
};
use anclav_net::{ProbedHostKey, probe_ssh_host_key};
use anyhow::{Context, Result, bail};
use zeroize::{Zeroize as _, Zeroizing};

use crate::ctx::Ctx;
use crate::safe_file::open_regular_file_nofollow;

/// Options for resolving an `Exit::Ssh` from CLI flags or MCP arguments.
pub(crate) struct SshExitResolve<'a> {
    pub(crate) endpoint_override: Option<(String, String, u16)>,
    pub(crate) ssh_server: Option<&'a str>,
    pub(crate) ssh_key: Option<&'a Path>,
    pub(crate) ssh_passphrase_file: Option<&'a Path>,
    pub(crate) ssh_host_key: Option<&'a str>,
    pub(crate) trust_host_key: bool,
    pub(crate) names: ProxyNames,
    pub(crate) interactive: bool,
    pub(crate) home_override: Option<&'a Path>,
}

/// Returns whether an `--exit` value uses the `ssh://` scheme.
pub(crate) fn is_ssh_exit_url(url: &str) -> bool {
    url.trim()
        .split_once("://")
        .is_some_and(|(scheme, _)| scheme.eq_ignore_ascii_case("ssh"))
}

/// Resolves an `Exit::Ssh` from CLI [`super::ExitArgs`].
pub(crate) fn resolve_cli_ssh_exit(
    args: &super::ExitArgs,
    ctx: Option<&Ctx>,
    names: ProxyNames,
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
    let opts = SshExitResolve {
        endpoint_override,
        ssh_server: args.ssh_server.as_deref(),
        ssh_key: args.ssh_key.as_deref(),
        ssh_passphrase_file: args.ssh_passphrase_file.as_deref(),
        ssh_host_key: args.ssh_host_key.as_deref(),
        trust_host_key: args.trust_host_key,
        names,
        interactive: true,
        home_override: None,
    };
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

    let host_key = resolve_host_key(&host, port, opts, pinned_host_key.as_deref())?;
    let key_owned = std::mem::take(&mut *private_key);
    let pass_owned = passphrase.take().map(|mut p| std::mem::take(&mut *p));
    let ssh = SshExit::new(&host, port, &user, &host_key, opts.names, key_owned, pass_owned)?;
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
    let pinned_host_key = if same_endpoint {
        read_server_pinned_host_key(&ctx.servers.known_hosts(&server.id))?
    } else {
        None
    };
    let private_key = match opts.ssh_key {
        Some(path) => read_private_key_file(path)?,
        None => resolve_server_private_key(ctx, &server, opts.home_override, opts.interactive)?,
    };
    Ok((user, host, port, private_key, pinned_host_key))
}

fn resolve_server_private_key(
    ctx: &Ctx,
    server: &Server,
    home_override: Option<&Path>,
    interactive: bool,
) -> Result<Zeroizing<String>> {
    match &server.key {
        ServerKey::Own(key_name) => {
            let path = resolve_own_key_path(home_override, key_name)?;
            read_private_key_file(&path)
        }
        ServerKey::Keychain(_) => {
            if interactive {
                ctx.prepare_secrets();
            } else {
                ctx.prepare_secrets_noninteractive()?;
            }
            let secrets = ServerVault::get(&*ctx.vault, &server.id).map_err(anyhow::Error::from_boxed)?;
            let Some(key) = secrets.key else {
                bail!(
                    "saved server '{}' has no private key in the secret store",
                    server.id
                );
            };
            let key = Zeroizing::new(key.0);
            validate_ssh_private_key(&key)?;
            Ok(key)
        }
    }
}

fn resolve_own_key_path(home_override: Option<&Path>, key_name: &KeyName) -> Result<PathBuf> {
    let name = key_name.as_str();
    if name.contains(['/', '\\']) || name.contains("..") {
        bail!("invalid SSH key name");
    }
    let home = match home_override {
        Some(dir) => dir.to_path_buf(),
        None => PathBuf::from(std::env::var_os("HOME").context("HOME environment variable is not set")?),
    };
    Ok(home.join(".ssh").join(name))
}

fn resolve_host_key(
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
                "saved server '{sid}' has no pinned host key for {host}:{port}; run 'anclav server check {sid}' \
                 or pass 'ssh_host_key' after verifying via network probe_ssh_host_key"
            );
        }
        bail!(
            "ssh_host_key is required for SSH exits via MCP (call probe_ssh_host_key and confirm the \
             fingerprint with the user first)"
        );
    }
    let probed = probe_ssh_host_key(host, port)?;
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
