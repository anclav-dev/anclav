//! The `--exit` arguments. Secrets never go on the command line (they would stay in
//! the shell's history and the process list): a proxy URL names only its user and
//! the password is typed without echo, read from `--password-file`, or read from
//! standard input; a WireGuard exit is a file. The one exception is `--proxy`, the
//! line a proxy provider hands out, which the person chose to paste whole: `--proxy -`
//! reads it without echo or from standard input instead.

#[path = "ssh_exit_arg.rs"]
pub(crate) mod ssh;

use std::path::{Path, PathBuf};

use anclav_domain::{
    Credentials, Exit, Proxy, ProxyId, ProxyKind, ProxyLine, ProxyNames, PublicExit, TorConfig, UrlPassword,
    WireGuard,
};
use anyhow::{Context, Result, bail};

use crate::ctx::Ctx;
use crate::secret_input::{first_line, read_secret};

#[derive(clap::Args, Debug, Default)]
#[command(group = clap::ArgGroup::new("exit_source").args(["exit", "proxy", "wg"]))]
#[command(group = clap::ArgGroup::new("exit_or_ssh").multiple(true).args(["exit", "proxy", "wg", "ssh_server"]))]
pub struct ExitArgs {
    /// Where the machine's traffic leaves: none, direct/system, tor, `http://[user@]host:port`,
    /// `socks5://[user@]host:port`, `ssh://user@host[:port]`, or `wireguard:<wg-quick .conf file>`.
    /// Takes effect on the next start.
    #[arg(long)]
    pub exit: Option<String>,
    /// Optional Tor bridge line (`obfs4 ...`, `snowflake ...`, `webtunnel ...`); repeatable.
    /// Implies `--exit tor` when no other exit flag is given.
    #[arg(long = "tor-bridge", value_name = "LINE")]
    pub tor_bridge: Vec<String>,
    /// A proxy as one line: scheme://user:pass@host:port, user:pass@host:port,
    /// host:port:user:pass, host:port@user:pass or host:port (an IPv6 host in
    /// brackets; user and password may be % escaped in the forms with an @). Without a scheme (http,
    /// socks5, socks5h, socks) the profile's current proxy type is kept. The line
    /// holds the password, so the shell keeps it in its history: `-` reads the line
    /// from standard input (typed without echo at a terminal) instead.
    #[arg(long)]
    pub proxy: Option<String>,
    /// A WireGuard `wg-quick` `.conf` file (keeps private keys off the command line).
    #[arg(long)]
    pub wg: Option<PathBuf>,
    /// A proxy's password, from the first line of this file (else it is asked for,
    /// or read from standard input when that is not a terminal).
    #[arg(long, requires = "exit_source")]
    pub password_file: Option<PathBuf>,
    /// Who resolves names for a proxy or SSH exit: proxy (default) or host.
    #[arg(long, requires = "exit_or_ssh", value_parser = parse_names)]
    pub names: Option<ProxyNames>,
    /// Path to an SSH private key file (`<= 64 KiB`) for `--exit ssh://...` or `--ssh-server`.
    #[arg(long = "ssh-key", value_name = "PATH")]
    pub ssh_key: Option<PathBuf>,
    /// Optional path to a file holding the SSH key passphrase (trailing `\r\n` trimmed).
    #[arg(long = "ssh-passphrase-file", value_name = "PATH")]
    pub ssh_passphrase_file: Option<PathBuf>,
    /// Pinned `OpenSSH` public host key (`"<key-type> <base64>"`) for an SSH exit.
    #[arg(long = "ssh-host-key", value_name = "KEY", conflicts_with = "trust_host_key")]
    pub ssh_host_key: Option<String>,
    /// Explicitly trust a probed SSH host key without an interactive prompt (`TOFU`).
    #[arg(long = "trust-host-key", conflicts_with = "ssh_host_key")]
    pub trust_host_key: bool,
    #[command(flatten)]
    pub jump: Box<JumpArgs>,
    /// Reuse a saved remote server's endpoint, pinned host key, and SSH key (standalone or with `--exit ssh://...`).
    #[arg(long = "ssh-server", value_name = "SERVER_ID", conflicts_with_all = ["proxy", "wg"])]
    pub ssh_server: Option<String>,
    /// A proxy of your saved list (`anclav proxies list`), by its id; a new one is
    /// added with `anclav proxies add`.
    #[arg(long = "saved-proxy", value_name = "PROXY_ID", conflicts_with_all = ["exit", "proxy", "wg", "ssh_server", "tor_bridge", "password_file"])]
    pub saved_proxy: Option<String>,
}

#[derive(clap::Args, Debug, Default)]
pub struct JumpArgs {
    /// Reach the target through this SSH bastion (`ssh://user@host[:port]`).
    #[arg(id = "ssh_jump", long = "ssh-jump", requires_all = ["exit", "ssh_jump_key"], conflicts_with = "ssh_server")]
    pub endpoint: Option<String>,
    /// Private key file for the bastion.
    #[arg(
        id = "ssh_jump_key",
        long = "ssh-jump-key",
        requires = "ssh_jump",
        value_name = "PATH"
    )]
    pub key: Option<PathBuf>,
    /// Optional passphrase file for the bastion key.
    #[arg(
        id = "ssh_jump_passphrase_file",
        long = "ssh-jump-passphrase-file",
        requires = "ssh_jump",
        value_name = "PATH"
    )]
    pub passphrase_file: Option<PathBuf>,
    /// Pinned public host key for the bastion. Otherwise confirm interactively.
    #[arg(
        id = "ssh_jump_host_key",
        long = "ssh-jump-host-key",
        requires = "ssh_jump",
        value_name = "KEY"
    )]
    pub host_key: Option<String>,
}

/// Printed as `WARNING: …` when `--names host` is given.
/// Said when a profile's exit becomes Tor (as the app asks before it).
pub(crate) const TOR_AGENTS_WARNING: &str = "Tor is not recommended for AI agents: many AI agent services block or \
     flag sign-ins through Tor, and the account may be limited. Working through Tor is also much slower. \
     For agents, a proxy or WireGuard is better.";

/// The warning for a profile whose exit becomes `next`, `current` now: only
/// when it becomes Tor, not when it already went out through Tor.
pub(crate) fn tor_warning(next: &Exit, current: &PublicExit) -> Option<&'static str> {
    (matches!(next, Exit::Tor(_)) && !matches!(current, PublicExit::Tor(_))).then_some(TOR_AGENTS_WARNING)
}

pub(crate) const HOST_NAMES_WARNING: &str = "with --names host this computer's DNS and your internet provider \
see every site name the machine visits, leaking visited domains outside the proxy exit; the default, proxy, keeps DNS inside the proxy";

fn parse_names(s: &str) -> Result<ProxyNames, String> {
    match s {
        "proxy" => Ok(ProxyNames::Proxy),
        "host" => Ok(ProxyNames::Host),
        _ => Err("proxy or host".into()),
    }
}

impl ExitArgs {
    fn has_ssh_companion_flags(&self) -> bool {
        self.jump.endpoint.is_some()
            || self.ssh_key.is_some()
            || self.ssh_passphrase_file.is_some()
            || self.ssh_host_key.is_some()
            || self.trust_host_key
    }

    /// A new exit (a server's route), with `ctx` available for `--ssh-server`; an
    /// SSH exit's host key is probed from here.
    pub fn exit_for_new_with_ctx(&self, ctx: &Ctx, exit_for: anclav_app::ExitFor) -> Result<Option<Exit>> {
        let profile = ssh::ForProfile {
            exit_for,
            current: &Exit::None,
        };
        self.exit_with_ctx(Some(ctx), &PublicExit::None, profile)
    }

    /// The exit of `whose` profile (exit now: `current`; `profile`: where its
    /// machine runs and its exit with secrets): an SSH exit's host key is probed
    /// from where its tunnel will connect, never past its entry hop.
    pub(crate) fn exit_for(
        &self,
        ctx: &Ctx,
        current: &PublicExit,
        profile: ssh::ForProfile<'_>,
        whose: ssh::ProbeFor,
    ) -> Result<Option<Exit>> {
        let exit = self.exit_at(Some(ctx), current, profile, Some(whose))?;
        if let Some(warning) = exit.as_ref().and_then(|next| tor_warning(next, current)) {
            eprintln!("WARNING: {warning}");
        }
        Ok(exit)
    }

    /// The exit these arguments describe, if any. `current`: the profile's exit now;
    /// a `--proxy` line without a scheme keeps its type of proxy.
    #[cfg(test)]
    pub fn exit(&self, current: &PublicExit) -> Result<Option<Exit>> {
        self.exit_with_ctx(None, current, ssh::ForProfile::HERE)
    }

    /// Whether these arguments name an exit through a saved server.
    pub(crate) fn wants_saved_server(&self) -> bool {
        self.ssh_server.is_some()
    }

    /// The saved proxy these arguments name, if any.
    pub(crate) fn saved_proxy(&self) -> Result<Option<ProxyId>> {
        Ok(self.saved_proxy.as_deref().map(ProxyId::try_from).transpose()?)
    }

    /// Whether these arguments name any exit.
    pub(crate) fn names_an_exit(&self) -> bool {
        self.saved_proxy.is_some()
            || self.exit.is_some()
            || self.proxy.is_some()
            || self.wg.is_some()
            || self.ssh_server.is_some()
            || !self.tor_bridge.is_empty()
    }

    /// The exit these arguments describe, with `ctx` available for `--ssh-server`;
    /// `profile`: the profile it is for (where its machine runs, its exit now).
    pub(crate) fn exit_with_ctx(
        &self,
        ctx: Option<&Ctx>,
        current: &PublicExit,
        profile: ssh::ForProfile<'_>,
    ) -> Result<Option<Exit>> {
        self.exit_at(ctx, current, profile, None)
    }

    /// The same, for the exit of `probe_for` (`None`: a server's own route).
    fn exit_at(
        &self,
        ctx: Option<&Ctx>,
        current: &PublicExit,
        profile: ssh::ForProfile<'_>,
        probe_for: Option<ssh::ProbeFor>,
    ) -> Result<Option<Exit>> {
        // A proxy of the list, copied (a server's route; a profile binds it).
        if let Some(id) = self.saved_proxy()? {
            let ctx = ctx.context("--saved-proxy needs the app's data")?;
            ctx.prepare_secrets();
            return Ok(Some(ctx.proxy_library().resolve(&id)?));
        }
        let is_ssh = self.ssh_server.is_some() || self.exit.as_deref().is_some_and(ssh::is_ssh_exit_url);
        if !is_ssh && self.has_ssh_companion_flags() {
            bail!(
                "--ssh-jump, --ssh-key, --ssh-passphrase-file, --ssh-host-key, and --trust-host-key require \
                 --exit ssh://user@host[:port] or --ssh-server <server-id>"
            );
        }
        let exit = if is_ssh {
            if self.proxy.is_some() || self.wg.is_some() {
                bail!("SSH exit flags cannot be combined with --proxy or --wg");
            }
            ssh::resolve_cli_ssh_exit(self, ctx, ProxyNames::Proxy, profile, probe_for)?
        } else {
            match (&self.exit, &self.proxy, &self.wg) {
                (Some(url), _, _) => parse(url, self.password_file.as_ref())?,
                (None, Some(line), _) => from_line(line, current, self.password_file.as_ref())?,
                (None, None, Some(path)) => {
                    if self.password_file.is_some() {
                        bail!("--password-file is for proxy exits");
                    }
                    from_wg_file(path)?
                }
                (None, None, None) if !self.tor_bridge.is_empty() => Exit::Tor(TorConfig::default()),
                (None, None, None) => return Ok(None),
            }
        };
        let exit = if self.tor_bridge.is_empty() {
            exit
        } else {
            match exit {
                Exit::Tor(_) => Exit::Tor(TorConfig::new(self.tor_bridge.clone())?),
                _ => bail!("--tor-bridge is only for Tor exits"),
            }
        };
        let Some(names) = self.names else {
            return Ok(Some(exit));
        };
        if names == ProxyNames::Host {
            println!("WARNING: {HOST_NAMES_WARNING}");
        }
        match exit {
            Exit::Http(p) => Ok(Some(Exit::Http(p.with_names(names)))),
            Exit::Socks5(p) => Ok(Some(Exit::Socks5(p.with_names(names)))),
            Exit::Ssh(s) => Ok(Some(Exit::Ssh(Box::new(s.with_names(names))))),
            _ => bail!("--names is for proxy and SSH exits"),
        }
    }
}

fn from_line(line: &str, current: &PublicExit, password_file: Option<&PathBuf>) -> Result<Exit> {
    let from_stdin = line == "-";
    let line = if from_stdin {
        read_secret("proxy line: ")?
    } else {
        line.to_owned()
    };
    let parsed = ProxyLine::parse(&line)?;
    // A password on the command line is seen by every process and kept by the shell.
    if parsed.password.is_some() && !from_stdin {
        bail!("this line carries a password: pass `--proxy -` and paste it at the prompt");
    }
    let kept = match current {
        PublicExit::Http(_) => Some(ProxyKind::Http),
        PublicExit::Socks5(_) => Some(ProxyKind::Socks5),
        _ => None,
    };
    let kind = parsed
        .kind
        .or(kept)
        .context("the line names no type and the profile has no proxy: start it with http:// or socks5://")?;
    let auth = match (parsed.user, parsed.password) {
        (None, _) => None,
        (Some(_), Some(_)) if password_file.is_some() => bail!("the password was given twice"),
        (Some(user), Some(password)) => Some(Credentials { user, password }),
        (Some(user), None) => Some(Credentials {
            user,
            password: password(password_file)?,
        }),
    };
    let proxy = Proxy::new(&parsed.host, parsed.port, auth)?;
    Ok(match kind {
        ProxyKind::Http => Exit::Http(proxy),
        ProxyKind::Socks5 => Exit::Socks5(proxy),
    })
}

fn from_wg_file(path: &Path) -> Result<Exit> {
    // A file, so the keys stay off the command line too.
    let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    Ok(Exit::WireGuard(Box::new(WireGuard::from_conf(&text)?)))
}

fn parse(url: &str, password_file: Option<&PathBuf>) -> Result<Exit> {
    if url.trim().eq_ignore_ascii_case("direct") {
        return Ok(Exit::System);
    }
    if let Some(path) = url.strip_prefix("wireguard:") {
        return from_wg_file(Path::new(path));
    }
    match Exit::url_password(url) {
        UrlPassword::Included => bail!(
            "leave the password out of the URL: give user@host:port, then type the \
             password when asked or give --password-file"
        ),
        UrlPassword::NotNeeded => Ok(Exit::from_url(url, None)?),
        UrlPassword::Wanted => Ok(Exit::from_url(url, Some(&password(password_file)?))?),
    }
}

fn password(file: Option<&PathBuf>) -> Result<String> {
    if let Some(path) = file {
        let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        return Ok(first_line(&text));
    }
    read_secret("proxy password: ")
}

#[cfg(test)]
#[path = "exit_arg_tests.rs"]
mod tests;
