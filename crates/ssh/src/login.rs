//! The ssh command line for one profile's machine.

use std::path::{Path, PathBuf};
use std::process::Command;

use anclav_app::{MachinePhase, MachineRuntime, RuntimeStatus, SshKeys};
use anclav_domain::{Profile, ProfileId};

use crate::Result;

/// Short on purpose: ssh adds a 17-character suffix while creating it, and socket
/// paths are limited to 104 bytes.
const MUX_SOCKET: &str = "mux";
/// What ssh appends to `ControlPath` while it creates the socket.
const MUX_TEMP_SUFFIX: usize = 17;
/// `sun_path` on macOS, the terminating NUL included.
const SOCKET_PATH_MAX: usize = 104;
/// How long an idle shared connection stays open.
const MUX_PERSIST: &str = "10m";

/// ssh always sends `TERM`; the host's own (e.g. a terminal app's name) would tell
/// the guest which terminal the person uses.
pub const GUEST_TERM: &str = "xterm-256color";

/// The system's ssh, looked for in absolute folders only: a relative `PATH`
/// entry (`.`, a project's `node_modules/.bin`) never stands in for it.
fn system_ssh() -> PathBuf {
    system_ssh_in(&std::env::var_os("PATH").unwrap_or_default())
}

fn system_ssh_in(path: &std::ffi::OsStr) -> PathBuf {
    anclav_host_program::ProgramDirs::only(std::env::split_paths(path).collect())
        .with_host_dirs()
        .find("ssh")
        .unwrap_or_else(|| PathBuf::from("/usr/bin/ssh"))
}

/// Builds logins: knows the program ssh runs as `ProxyCommand` (`<program> proxy
/// <socket>`, the `anclav` command line) and where each profile's known hosts are.
pub struct Ssh {
    proxy: PathBuf,
    known_hosts: Box<dyn Fn(&ProfileId) -> PathBuf + Send + Sync>,
}

impl std::fmt::Debug for Ssh {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ssh")
            .field("proxy", &self.proxy)
            .finish_non_exhaustive()
    }
}

/// Everything ssh needs to log into one machine, as option values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Login {
    /// `-o` options, in order, without the `-o`.
    options: Vec<String>,
    key: PathBuf,
    destination: String,
}

impl Ssh {
    pub fn new(proxy: PathBuf, known_hosts: impl Fn(&ProfileId) -> PathBuf + Send + Sync + 'static) -> Self {
        Self {
            proxy,
            known_hosts: Box::new(known_hosts),
        }
    }

    pub fn login(
        &self,
        profile: &Profile,
        runtime: &impl MachineRuntime,
        keys: &impl SshKeys,
    ) -> Result<Login> {
        let socket = runtime.ssh_socket(&profile.id);
        // A running machine answers as what it booted with, until it restarts.
        let status = runtime.reported_status(&profile.id)?;
        let identity = status.identity(profile);
        let mut options = vec![
            "IdentitiesOnly=yes".to_owned(),
            "ForwardAgent=no".to_owned(),
            "ForwardX11=no".to_owned(),
            format!("StrictHostKeyChecking={}", host_key_checking(&status)),
            "LogLevel=ERROR".to_owned(),
            "SendEnv=-*".to_owned(),
            // Keys leave at once. ssh 9.5+ sends typed keys only every 20 ms (with
            // decoy packets between) so that their timing does not show on the
            // network; this connection never leaves the computer, and the wait made
            // every echo, ^C included, lag 10–20 ms. Older ssh has no such option:
            // it is told to skip it rather than refuse the line.
            "IgnoreUnknown=ObscureKeystrokeTiming".to_owned(),
            "ObscureKeystrokeTiming=no".to_owned(),
            format!(
                "UserKnownHostsFile={}",
                config_path(&(self.known_hosts)(&profile.id))?
            ),
            // The guest makes new host keys with a new machine-id; keyed by it, the
            // new keys are a new host rather than a "changed identification" error.
            format!("HostKeyAlias=machine-{}", identity.machine_id.as_str()),
            proxy_command(&self.proxy, &socket, profile)?,
        ];
        options.extend(mux_options(&socket)?);
        Ok(Login {
            options,
            key: keys.private_key(&profile.id),
            destination: format!("{}@{}", identity.user.as_str(), identity.hostname.as_str()),
        })
    }
}

/// `ProxyCommand` for one profile: always includes `--profile <id>` so
/// `anclav proxy` can transparently wake stopped local machines or restore
/// server SSH forwards when the socket is absent.
fn proxy_command(proxy: &Path, socket: &Path, profile: &Profile) -> Result<String> {
    let id = profile.id.as_str();
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return Err(format!("invalid profile id for ProxyCommand: {id}").into());
    }
    Ok(format!(
        "ProxyCommand={} proxy {} --profile {}",
        shell_word(proxy)?,
        shell_word(socket)?,
        shell_quote(&id.replace('%', "%%"))?
    ))
}

/// A new machine's host key is recorded only once the identifiers it booted with
/// are applied (it runs and is ready, or a later login finds it so); before that
/// its sshd may still hold the keys of the machine-id it had. A key other than
/// the recorded one is always refused.
fn host_key_checking(status: &RuntimeStatus) -> &'static str {
    match status {
        RuntimeStatus::Running { phase, .. } if *phase != MachinePhase::Ready => "yes",
        _ => "accept-new",
    }
}

/// One connection per machine, reused by later commands (no new handshake or sshd
/// start each time); it lives in the run directory and dies with the VM. Skipped when
/// the socket path would be too long (a long `ANCLAV_HOME`): ssh then fails outright.
fn mux_options(ssh_socket: &Path) -> Result<Vec<String>> {
    let path = ssh_socket.with_file_name(MUX_SOCKET);
    if path.as_os_str().len() + MUX_TEMP_SUFFIX >= SOCKET_PATH_MAX {
        return Ok(vec!["ControlMaster=no".into()]);
    }
    Ok(vec![
        "ControlMaster=auto".into(),
        format!("ControlPersist={MUX_PERSIST}"),
        format!("ControlPath={}", config_path(&path)?),
    ])
}

impl Login {
    /// The arguments after `ssh`. `-F /dev/null`: the host's `~/.ssh/config` (and its
    /// `SendEnv LANG LC_*`) is not read.
    pub fn args(&self, remote: &[String]) -> Result<Vec<String>> {
        self.args_with_tty(remote, false)
    }

    fn args_with_tty(&self, remote: &[String], force_tty: bool) -> Result<Vec<String>> {
        let mut args = vec!["-F".to_owned(), "/dev/null".to_owned()];
        for o in &self.options {
            args.push("-o".into());
            args.push(o.clone());
        }
        args.push("-i".into());
        args.push(utf8(&self.key)?.to_owned());
        if force_tty {
            args.push("-t".into());
        }
        args.push(self.destination.clone());
        args.extend(remote.iter().cloned());
        Ok(args)
    }

    /// ssh, ready to run.
    pub fn command(&self, remote: &[String]) -> Result<Command> {
        self.command_with_tty(remote, false)
    }

    /// ssh, optionally forcing PTY allocation (`-t`) when running a remote interactive shell command.
    pub fn command_with_tty(&self, remote: &[String], force_tty: bool) -> Result<Command> {
        let mut cmd = Command::new(system_ssh());
        cmd.args(self.args_with_tty(remote, force_tty)?)
            .env("TERM", GUEST_TERM);
        Ok(cmd)
    }

    /// One line to paste into any terminal (sh, bash, zsh, fish).
    pub fn shell_line(&self) -> Result<String> {
        let words: Vec<String> = self
            .args(&[])?
            .iter()
            .map(|a| shell_quote(a))
            .collect::<std::result::Result<_, _>>()?;
        Ok(format!("TERM={GUEST_TERM} ssh {}", words.join(" ")))
    }

    /// The same options as an ssh config `Host` block.
    pub(crate) fn host_block(&self, alias: &str) -> Result<String> {
        let (user, host) = self
            .destination
            .split_once('@')
            .unwrap_or(("", &self.destination));
        let mut lines = vec![
            format!("Host {alias}"),
            format!("  HostName {host}"),
            format!("  User {user}"),
            format!("  IdentityFile {}", config_path(&self.key)?),
        ];
        for o in &self.options {
            let (key, value) = o.split_once('=').unwrap_or((o, ""));
            // Persistent HostEntries live on disk across boot/stop cycles: always
            // emit `accept-new` so a transient Booting/Stopping/Failed phase never
            // freezes `StrictHostKeyChecking yes` into managed ssh_config.
            let value = if key == "StrictHostKeyChecking" {
                "accept-new"
            } else {
                value
            };
            lines.push(format!("  {key} {value}"));
        }
        Ok(lines.join("\n") + "\n")
    }
}

fn utf8(p: &Path) -> Result<&str> {
    Ok(p.to_str().ok_or("ssh cannot take a path that is not UTF-8")?)
}

/// A path as an ssh option value: double-quoted (the default data directory has a
/// space in it) and with `%` escaped, since ssh expands `%` tokens there.
pub(crate) fn config_path(p: &Path) -> Result<String> {
    let s = utf8(p)?;
    if s.contains('"') || s.chars().any(char::is_control) {
        return Err(format!("ssh cannot take a path with quotes or control characters: {s:?}").into());
    }
    Ok(format!("\"{}\"", s.replace('%', "%%")))
}

/// A path as one word for the shell ssh runs `ProxyCommand` with, `%` escaped.
fn shell_word(p: &Path) -> Result<String> {
    let s = utf8(p)?;
    if s.chars().any(char::is_control) {
        return Err(format!("ssh cannot take a path with control characters: {s:?}").into());
    }
    Ok(shell_quote(&s.replace('%', "%%"))?)
}

/// One shell word: as it is when nothing in it is special, else single-quoted;
/// rejects embedded NUL bytes.
pub use anclav_domain::shell_quote;

#[cfg(test)]
#[path = "login_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests fail by panicking")]
mod host_block_tests {
    use super::*;

    #[test]
    fn host_block_always_emits_accept_new_even_when_login_was_built_mid_boot() {
        let login = Login {
            options: vec!["IdentitiesOnly=yes".into(), "StrictHostKeyChecking=yes".into()],
            key: PathBuf::from("/data/id_ed25519"),
            destination: "dev@box".into(),
        };
        let block = login.host_block("anclav-work").unwrap();
        assert!(block.contains("  StrictHostKeyChecking accept-new\n"), "{block}");
        assert!(!block.contains("StrictHostKeyChecking yes"), "{block}");
    }
}
