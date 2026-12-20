//! The exact ssh command line and environment the app uses for a server: every
//! option pinned here (`-F none`: neither the person's `~/.ssh/config` nor the
//! system's, which on macOS sends `LANG` and `LC_*`), nothing forwarded, the host
//! key pinned in the app's data. Built as data so a test reads what runs.

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::Arc;

use anclav_app::Ran;

use anclav_domain::Server;

use crate::command_login::Login;
use crate::own_key_stage::StagedOwnKey;

/// How long reaching the server may take.
const CONNECT_TIMEOUT_S: u32 = 15;
/// The same through a route: its first bytes may come only after the route
/// itself is up (another server's connection, Tor's circuit), so the route's
/// own failure is told rather than ssh's wait for the banner.
const ROUTED_CONNECT_TIMEOUT_S: u32 = 45;
/// A dead connection is seen after `ALIVE_INTERVAL_S` × `ALIVE_COUNT` seconds.
const ALIVE_INTERVAL_S: u32 = 15;
const ALIVE_COUNT: u32 = 3;
/// How long an idle connection stays open after its last command.
pub const PERSIST_S: u32 = 600;
/// The only programs the ssh process (and its `ProxyCommand`) may look for.
const PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

/// Where a server's connection keeps its parts (all in the app's private run
/// folder, except the person's own key).
#[derive(Debug, Clone)]
pub struct Paths {
    pub control: PathBuf,
    pub agent: PathBuf,
    /// The public half of a Keychain key, so ssh offers only it.
    pub public: PathBuf,
    /// The route's socket, when the server has a route.
    pub route: Option<PathBuf>,
    pub known_hosts: PathBuf,
    /// The person's key pair in `~/.ssh`, for a server that uses one.
    pub own_key: Option<PathBuf>,
}

/// An ssh invocation as data: what runs, with exactly this environment.
#[derive(Debug, Clone)]
pub struct Call {
    /// The `ssh` that runs: the system's, from absolute folders only
    /// ([`host_program`]).
    pub program: PathBuf,
    pub args: Vec<OsString>,
    /// The whole environment (the app's own is cleared).
    pub env: Vec<(OsString, OsString)>,
    /// Optional ephemeral `0o600` copy of an overly permissive `own_key` file
    /// (e.g., WSL2 `DrvFs` `0777`), zeroized and unlinked when the last handle drops.
    pub(crate) staged_key: Option<Arc<StagedOwnKey>>,
}

impl PartialEq for Call {
    fn eq(&self, other: &Self) -> bool {
        self.program == other.program && self.args == other.args && self.env == other.env
    }
}

impl Eq for Call {}

impl Call {
    pub fn command(&self) -> std::process::Command {
        let mut cmd = std::process::Command::new(&self.program);
        cmd.env_clear().envs(self.env.iter().cloned()).args(&self.args);
        cmd
    }

    pub(crate) fn keep_staged_key(&self) -> Option<Arc<StagedOwnKey>> {
        self.staged_key.clone()
    }
}

/// The system's `ssh` (or `ssh-agent`, `ssh-add`) from absolute folders only,
/// never one a folder on the caller's `PATH` holds (A-05); one not installed is
/// named where it fails to start.
pub(crate) fn host_program(name: &str) -> PathBuf {
    anclav_host_program::host_program(name).unwrap_or_else(|| Path::new("/usr/bin").join(name))
}

/// `'…'` for the `ProxyCommand`'s shell, whatever the path holds; `%` is
/// ssh's token sign there. Rejects embedded NUL bytes.
fn quoted(path: &Path) -> Result<String, anclav_domain::NulByteError> {
    let escaped = path.to_string_lossy().replace('%', "%%");
    anclav_domain::shell_quote_single(&escaped)
}

/// A path as an option's value: ssh splits values at spaces unless quoted (the
/// data folder is in «Application Support») and expands `%` tokens in them.
pub(crate) fn path_value(path: &Path) -> String {
    let text = path.to_string_lossy().replace('%', "%%");
    if text.contains(char::is_whitespace) {
        format!("\"{text}\"")
    } else {
        text
    }
}

pub(crate) fn option(args: &mut Vec<OsString>, key: &str, value: impl AsRef<std::ffi::OsStr>) {
    let mut o = OsString::from(format!("{key}="));
    o.push(value);
    args.push("-o".into());
    args.push(o);
}

/// The options every call to `server` carries, then `extra`, then the server.
/// `pipe`: the program that joins ssh to the route's socket (`<pipe> proxy
/// <socket>`); `own_agent`: the person's own agent, for their own keys.
pub fn call(
    server: &Server,
    paths: &Paths,
    pipe: &Path,
    own_agent: Option<&OsString>,
    extra: &[&str],
) -> Call {
    call_as(server, paths, pipe, &Login::App { own_agent }, extra)
}

/// As [`call`], logging in as `login` says.
pub fn call_as(server: &Server, paths: &Paths, pipe: &Path, login: &Login<'_>, extra: &[&str]) -> Call {
    let mut args: Vec<OsString> = vec!["-F".into(), "none".into()];
    option(&mut args, "StrictHostKeyChecking", login.host_key_checking());
    for (key, value) in [
        ("GlobalKnownHostsFile", "none"),
        ("CheckHostIP", "no"),
        ("UpdateHostKeys", "no"),
        ("ForwardAgent", "no"),
        ("ForwardX11", "no"),
        ("ForwardX11Trusted", "no"),
        ("PermitLocalCommand", "no"),
        ("Tunnel", "no"),
        ("HostbasedAuthentication", "no"),
        ("GSSAPIAuthentication", "no"),
        ("LogLevel", "ERROR"),
    ] {
        option(&mut args, key, value);
    }
    let connect_s = if paths.route.is_some() {
        ROUTED_CONNECT_TIMEOUT_S
    } else {
        CONNECT_TIMEOUT_S
    };
    option(&mut args, "ConnectTimeout", connect_s.to_string());
    option(&mut args, "ServerAliveInterval", ALIVE_INTERVAL_S.to_string());
    option(&mut args, "ServerAliveCountMax", ALIVE_COUNT.to_string());
    option(&mut args, "UserKnownHostsFile", path_value(&paths.known_hosts));
    if paths.control.as_os_str().is_empty() {
        option(&mut args, "ControlMaster", "no");
        option(&mut args, "ControlPath", "none");
    } else {
        option(&mut args, "ControlPath", path_value(&paths.control));
    }
    let mut env: Vec<(OsString, OsString)> = vec![("PATH".into(), PATH.into())];
    login.apply(server, paths, &mut args, &mut env);
    if let Some(route) = &paths.route {
        // ssh runs it as `exec <command>` itself. If a synthetic path carries an
        // embedded NUL byte, fail closed (`false`) instead of panicking or truncating.
        let command = match (quoted(pipe), quoted(route)) {
            (Ok(p), Ok(r)) => format!("{p} proxy {r}"),
            _ => "false".to_owned(),
        };
        option(&mut args, "ProxyCommand", command);
    }
    args.extend(extra.iter().map(OsString::from));
    args.push("-p".into());
    args.push(server.port.to_string().into());
    args.push("-l".into());
    args.push(server.user.as_str().into());
    args.push("--".into());
    args.push(server.host.as_str().into());
    Call {
        program: host_program("ssh"),
        args,
        env,
        staged_key: None,
    }
}

/// A command for the server's shell with a neutral environment: UTC and the C
/// locale, whatever this computer's are.
pub fn remote(command: &str) -> OsString {
    format!("env TZ=UTC LANG=C.UTF-8 LC_ALL=C.UTF-8 {command}").into()
}

/// How much of an upload goes between two progress reports.
const UPLOAD_CHUNK: usize = 256 * 1024;

/// Copies `from` into ssh's input, telling `sent` the bytes so far; closes the
/// input after, so the server's side sees the end.
pub fn send(from: &mut impl io::Read, mut to: impl Write, sent: &mut dyn FnMut(u64)) -> io::Result<()> {
    let mut buf = vec![0; UPLOAD_CHUNK];
    let mut total = 0u64;
    loop {
        let n = from.read(&mut buf)?;
        if n == 0 {
            return Ok(());
        }
        to.write_all(&buf[..n])?;
        total += n as u64;
        sent(total);
    }
}

pub fn ran(out: Output) -> Ran {
    Ran {
        code: out.status.code(),
        stdout: out.stdout,
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// A path on the server the app writes: absolute, of plain characters only, so
/// it needs no quoting in the server's shell.
pub fn plain_remote(path: &str) -> Result<(), anclav_app::AdapterError> {
    let ok = path.starts_with('/')
        && !path.contains("..")
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'-' | b'_' | b'+'));
    if ok {
        Ok(())
    } else {
        Err(format!("not a plain path on the server: {path:?}").into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anclav_domain::{
        KeyName, PublicKey, SSH_PORT, ServerHost, ServerId, ServerKey, ServerName, ServerUser,
    };

    fn server(key: ServerKey) -> Server {
        Server::new(
            ServerId::try_from("0123456789abcdef").unwrap(),
            ServerName::try_from("box").unwrap(),
            ServerHost::try_from("example.com").unwrap(),
            SSH_PORT,
            ServerUser::try_from("deploy").unwrap(),
            key,
        )
    }

    fn paths(route: bool) -> Paths {
        Paths {
            control: "/run/s.ctl".into(),
            agent: "/run/s.agent".into(),
            public: "/run/s.pub".into(),
            route: route.then(|| "/run/it's.route".into()),
            known_hosts: "/data/servers/s.known_hosts".into(),
            own_key: None,
        }
    }

    fn text(call: &Call) -> String {
        call.args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn the_command_line_pins_every_option_and_forwards_nothing() {
        let keychain = ServerKey::Keychain(PublicKey::try_from("ssh-ed25519 AAAA").unwrap());
        let call = call(
            &server(keychain),
            &paths(false),
            Path::new("/app/anclav"),
            None,
            &[],
        );
        let line = text(&call);
        assert!(line.starts_with("-F none "), "no config but ours: {line}");
        for pinned in [
            "ForwardAgent=no",
            "ForwardX11=no",
            "IdentitiesOnly=yes",
            "IdentityAgent=/run/s.agent",
            "UserKnownHostsFile=/data/servers/s.known_hosts",
            "GlobalKnownHostsFile=none",
            "BatchMode=yes",
        ] {
            assert!(line.contains(pinned), "{pinned} missing: {line}");
        }
        for never in [
            "SendEnv",
            "SetEnv",
            "ForwardAgent=yes",
            "-A ",
            "-X ",
            "ProxyCommand",
            ".ssh",
        ] {
            assert!(!line.contains(never), "{never} in {line}");
        }
        assert!(line.ends_with("-p 22 -l deploy -- example.com"), "{line}");
        assert_eq!(
            call.env,
            vec![("PATH".into(), PATH.into())],
            "nothing of the app's environment"
        );
    }

    #[test]
    fn a_routed_server_is_reached_only_through_its_socket() {
        let own = ServerKey::Own(KeyName::try_from("id_ed25519").unwrap());
        let mut p = paths(true);
        p.own_key = Some("/home/me/.ssh/id_ed25519".into());
        let agent = OsString::from("/tmp/agent.sock");
        let call = call(
            &server(own),
            &p,
            Path::new("/Applications/O nclave/anclav"),
            Some(&agent),
            &[],
        );
        let line = text(&call);
        assert!(
            line.contains(r"ProxyCommand='/Applications/O nclave/anclav' proxy '/run/it'\''s.route'"),
            "{line}"
        );
        assert!(line.contains("IdentityFile=/home/me/.ssh/id_ed25519"));
        let mut spaced = paths(false);
        spaced.control = "/Library/Application Support/E/s.ctl".into();
        let keychain = ServerKey::Keychain(PublicKey::try_from("ssh-ed25519 AAAA").unwrap());
        let line = text(&super::call(
            &server(keychain),
            &spaced,
            Path::new("/e"),
            None,
            &[],
        ));
        assert!(
            line.contains(r#"ControlPath="/Library/Application Support/E/s.ctl""#),
            "{line}"
        );
        assert!(
            call.env.contains(&("SSH_AUTH_SOCK".into(), agent)),
            "the person's own agent, for their own key"
        );
        assert_eq!(call.env.len(), 2);
    }

    #[test]
    fn a_remote_command_runs_in_utc_and_the_c_locale() {
        assert_eq!(
            remote("sh -s"),
            OsString::from("env TZ=UTC LANG=C.UTF-8 LC_ALL=C.UTF-8 sh -s")
        );
    }

    #[test]
    fn ssh_and_its_agent_are_started_from_absolute_folders_only() {
        let call = Call {
            program: host_program("ssh"),
            args: vec![],
            env: vec![],
            staged_key: None,
        };
        for program in [
            call.command().get_program().to_owned(),
            host_program("ssh-agent").into_os_string(),
            host_program("ssh-add").into_os_string(),
        ] {
            assert!(Path::new(&program).is_absolute(), "{program:?}");
        }
    }

    #[test]
    fn synthetic_nul_in_route_path_fails_closed_without_panicking() {
        assert!(quoted(Path::new("/tmp/a\0b")).is_err());
        let mut p = paths(true);
        p.route = Some(PathBuf::from("/tmp/bad\0route"));
        let line = text(&call(
            &server(ServerKey::Own(
                KeyName::try_from("id_ed25519".to_owned()).unwrap(),
            )),
            &p,
            Path::new("/app/anclav"),
            None,
            &[],
        ));
        assert!(line.contains("ProxyCommand=false"), "{line}");
    }
}
