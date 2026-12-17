//! `anclav server check`: the server is checked with the app's key only. One
//! that does not take it yet gets it with one login the person asks for
//! (`--password`, or `--with-key <file>` for one key pair of theirs in
//! `~/.ssh`), and only after they confirmed the server's host key (ADR 0019):
//! their keys are never offered unasked, and nothing goes to a server they did
//! not recognise.

use std::io::{self, BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};

use anclav_app::{HostKey, key_refused};
use anclav_domain::{KeyName, Server};
use anyhow::{Context, Result, bail, ensure};
use zeroize::Zeroizing;

use crate::ctx::Ctx;
use crate::secret_input::read_secret;
use crate::server::server_id;
use crate::server_fmt::print_server_details;

#[derive(clap::Args, Debug, Clone, Default, PartialEq, Eq)]
pub struct AddKeyArgs {
    /// If the server does not take the app's key, ask for the account's
    /// password (typed without echo, or a line of stdin) and add the key with
    /// it once.
    #[arg(long, conflicts_with = "with_key")]
    pub password: bool,
    /// If the server does not take the app's key, add it with one login with
    /// this key pair of yours in ~/.ssh: only it is offered, never your agent.
    #[arg(long, value_name = "FILE")]
    pub with_key: Option<PathBuf>,
    /// The server's host key fingerprint (SHA256:…) you compared with its
    /// console, to confirm it without a terminal.
    #[arg(long, value_name = "SHA256")]
    pub host_key: Option<String>,
}

pub fn check(ctx: &Ctx, id: &str, args: &AddKeyArgs) -> Result<()> {
    let sid = server_id(id)?;
    ctx.prepare_secrets();
    let svc = ctx.servers_service();
    let mut server = svc.check(&sid)?;
    let refused = key_refused(&server);
    let key = args.with_key.as_deref().map(key_name).transpose()?;
    let asked = key.is_some() || (args.password && refused == Some(false));
    if refused.is_some() && asked {
        confirm_host_key(ctx, &server, args.host_key.as_deref())?;
        server = if let Some(name) = &key {
            svc.add_key_with_own_key(&sid, name)?
        } else {
            let prompt = format!("password of {}@{}: ", server.user, server.host);
            let typed = Zeroizing::new(read_secret(&prompt)?);
            svc.add_key_with_password(&sid, &typed)?
        };
    }
    print_server_details(ctx, &server);
    let hint = match key_refused(&server) {
        Some(false) => {
            "next        anclav server check <id> --password, or --with-key ~/.ssh/<key> \
             (adds the app's key with one login)"
        }
        Some(true) => {
            "the server takes keys only: anclav server check <id> --with-key ~/.ssh/<key>, \
             or add the public key to its ~/.ssh/authorized_keys"
        }
        None => return Ok(()),
    };
    println!("  {}", hint.replace("<id>", id));
    Ok(())
}

/// The key pair's name in `~/.ssh` from `file`: a bare name, or a path to
/// it (or its `.pub`) in `~/.ssh`.
fn key_name(file: &Path) -> Result<KeyName> {
    let name = file
        .file_name()
        .and_then(|n| n.to_str())
        .context("give a key pair's file in ~/.ssh")?;
    let name = name.strip_suffix(".pub").unwrap_or(name);
    if let Some(dir) = file.parent().filter(|d| !d.as_os_str().is_empty()) {
        let home = std::env::var_os("HOME").context("HOME is not set")?;
        let ssh = Path::new(&home).join(".ssh");
        let same = dir == ssh || matches!((dir.canonicalize(), ssh.canonicalize()), (Ok(a), Ok(b)) if a == b);
        ensure!(same, "the key pair must be in ~/.ssh: {}", file.display());
    }
    Ok(KeyName::try_from(name)?)
}

/// Shows the server's pinned host key and keeps the person's word that it is
/// their server's; one confirmed before needs nothing.
fn confirm_host_key(ctx: &Ctx, server: &Server, given: Option<&str>) -> Result<()> {
    let svc = ctx.servers_service();
    if svc.host_key_confirmed(server)? {
        return Ok(());
    }
    let pin = svc
        .host_key(&server.id)?
        .context("the server's host key is not pinned yet: check the server first")?;
    let stdin = io::stdin();
    let tty = stdin.is_terminal();
    confirmed_by_person(&pin, given, tty, stdin.lock(), io::stderr().lock())?;
    svc.confirm_host_key(&server.id, &pin.fingerprint)?;
    Ok(())
}

/// The file on the server that holds a host key of `kind`.
pub(crate) fn host_key_file(kind: &str) -> &'static str {
    if kind.starts_with("ecdsa") {
        "/etc/ssh/ssh_host_ecdsa_key.pub"
    } else if kind == "ssh-rsa" {
        "/etc/ssh/ssh_host_rsa_key.pub"
    } else {
        "/etc/ssh/ssh_host_ed25519_key.pub"
    }
}

/// Prints `pin` with how to compare it, then takes `--host-key` when it is
/// exactly `pin`, or a `y` typed at a terminal; anything else refuses.
pub(crate) fn confirmed_by_person<R: BufRead, W: Write>(
    pin: &HostKey,
    given: Option<&str>,
    tty: bool,
    mut input: R,
    mut out: W,
) -> Result<()> {
    writeln!(out, "The server's host key (how it proves it is your server):")?;
    writeln!(out, "  {} {}", pin.kind, pin.fingerprint)?;
    writeln!(
        out,
        "Compare it with your hosting provider's console, or run on the server:"
    )?;
    writeln!(out, "  ssh-keygen -lf {}", host_key_file(&pin.kind))?;
    if let Some(given) = given {
        ensure!(
            given.trim() == pin.fingerprint,
            "--host-key is not the server's host key: nothing was sent"
        );
        return Ok(());
    }
    ensure!(
        tty,
        "confirm it at a terminal, or pass --host-key with the fingerprint you compared"
    );
    write!(out, "Is this your server? [y/N] ")?;
    out.flush()?;
    let mut answer = String::new();
    input.read_line(&mut answer)?;
    let answer = answer.trim();
    if answer.eq_ignore_ascii_case("y") || answer.eq_ignore_ascii_case("yes") {
        Ok(())
    } else {
        bail!("the server's host key was not confirmed: nothing was sent")
    }
}

#[cfg(test)]
#[path = "server_key_tests.rs"]
mod tests;
