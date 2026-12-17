//! How ssh logs in to a server: with the server's own key (every connection),
//! or once, to add that key while the server does not take it yet, with the
//! one key pair of theirs the person picked or the account's password (ADR
//! 0019). A one-time login goes only to the host key the person confirmed.

use std::ffi::OsString;
use std::path::Path;

use anclav_domain::{PasswordMethod, Server, ServerKey};

use crate::command::{Paths, option, path_value};

/// The variable that names the socket where the app answers ssh's password
/// prompt, once ([`crate::askpass`]).
pub const ASKPASS_SOCKET: &str = "ANCLAV_ASKPASS";

/// Who ssh logs in as.
#[derive(Debug, Clone, Copy)]
pub enum Login<'a> {
    /// The server's key: a Keychain key through its private agent, or the
    /// person's chosen key pair (with `own_agent`, their agent's socket).
    App { own_agent: Option<&'a OsString> },
    /// The one key pair of the person's they picked (`file`), once: only it,
    /// never their agent or another key.
    OwnKey { file: &'a Path },
    /// The account's password, once, by `method` only: ssh asks `askpass`
    /// (the app's own program), which reads it from the app's one-answer
    /// `socket`.
    Password {
        askpass: &'a Path,
        socket: &'a Path,
        method: PasswordMethod,
    },
}

impl Login<'_> {
    /// How ssh takes the server's host key: the app's own key pins it at the
    /// first contact; a one-time login, which hands the server a password or
    /// the person's key, goes only to the key already pinned there (and
    /// confirmed by the person, `SshRemote::login_once`), never pins one.
    pub const fn host_key_checking(&self) -> &'static str {
        match self {
            Self::App { .. } => "accept-new",
            Self::OwnKey { .. } | Self::Password { .. } => "yes",
        }
    }

    /// Its options and environment: only the way it names is offered, and
    /// nothing is ever asked of a person at a terminal.
    pub fn apply(
        &self,
        server: &Server,
        paths: &Paths,
        args: &mut Vec<OsString>,
        env: &mut Vec<(OsString, OsString)>,
    ) {
        option(args, "IdentitiesOnly", "yes");
        match *self {
            Self::App { own_agent } => {
                only(args, "publickey");
                app_key(server, paths, own_agent, args, env);
            }
            Self::OwnKey { file } => {
                only(args, "publickey");
                option(args, "IdentityFile", path_value(file));
                option(args, "IdentityAgent", "none");
            }
            Self::Password {
                askpass,
                socket,
                method,
            } => {
                only(args, method.ssh_name());
                option(args, "IdentityAgent", "none");
                option(args, "NumberOfPasswordPrompts", "1");
                env.push(("SSH_ASKPASS".into(), askpass.as_os_str().to_owned()));
                env.push(("SSH_ASKPASS_REQUIRE".into(), "force".into()));
                env.push((ASKPASS_SOCKET.into(), socket.as_os_str().to_owned()));
            }
        }
    }
}

/// Offers ssh's one way in `method` and no other, so one try is one attempt
/// in the server's log (a ban on failed logins counts them).
fn only(args: &mut Vec<OsString>, method: &str) {
    let on = |m: &str| if m == method { "yes" } else { "no" };
    option(
        args,
        "BatchMode",
        if method == "publickey" { "yes" } else { "no" },
    );
    option(args, "PubkeyAuthentication", on("publickey"));
    option(args, "PasswordAuthentication", on("password"));
    option(args, "KbdInteractiveAuthentication", on("keyboard-interactive"));
    option(args, "PreferredAuthentications", method);
}

/// The server's own key: the person's key pair with their agent, or the
/// Keychain key's public half with its private agent.
fn app_key(
    server: &Server,
    paths: &Paths,
    own_agent: Option<&OsString>,
    args: &mut Vec<OsString>,
    env: &mut Vec<(OsString, OsString)>,
) {
    if let (ServerKey::Own(_), Some(file)) = (&server.key, &paths.own_key) {
        option(args, "IdentityFile", path_value(file));
        if let Some(sock) = own_agent {
            env.push(("SSH_AUTH_SOCK".into(), sock.clone()));
        } else {
            option(args, "IdentityAgent", "none");
        }
    } else {
        option(args, "IdentityFile", path_value(&paths.public));
        option(args, "IdentityAgent", path_value(&paths.agent));
    }
}

#[cfg(test)]
mod tests {
    use anclav_domain::{PublicKey, SSH_PORT, ServerHost, ServerId, ServerName, ServerUser};

    use std::path::PathBuf;

    use super::*;
    use crate::command::call_as;

    fn server() -> Server {
        Server::new(
            ServerId::try_from("0123456789abcdef").unwrap(),
            ServerName::try_from("box").unwrap(),
            ServerHost::try_from("example.com").unwrap(),
            SSH_PORT,
            ServerUser::try_from("root").unwrap(),
            ServerKey::Keychain(PublicKey::try_from("ssh-ed25519 AAAA").unwrap()),
        )
    }

    fn once_paths() -> Paths {
        Paths {
            control: PathBuf::new(),
            agent: "/run/s.agent".into(),
            public: "/run/s.pub".into(),
            route: Some("/run/s.route".into()),
            known_hosts: "/data/servers/s.known_hosts".into(),
            own_key: None,
        }
    }

    fn line(args: &[OsString]) -> String {
        args.iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn env(call: &crate::command::Call) -> Vec<String> {
        call.env
            .iter()
            .map(|(k, v)| format!("{}={}", k.to_string_lossy(), v.to_string_lossy()))
            .collect()
    }

    #[test]
    fn a_password_login_goes_to_askpass_only_by_one_way_and_to_the_pinned_key_only() {
        let socket = Path::new("/run/s.ask");
        let login = Login::Password {
            askpass: Path::new("/app/anclav"),
            socket,
            method: PasswordMethod::Password,
        };
        let call = call_as(&server(), &once_paths(), Path::new("/app/anclav"), &login, &[]);
        let text = line(&call.args);
        for pinned in [
            "BatchMode=no",
            "PubkeyAuthentication=no",
            "PasswordAuthentication=yes",
            "KbdInteractiveAuthentication=no",
            "PreferredAuthentications=password",
            "NumberOfPasswordPrompts=1",
            "IdentityAgent=none",
            "ControlPath=none",
            "StrictHostKeyChecking=yes",
            "UserKnownHostsFile=/data/servers/s.known_hosts",
            "ProxyCommand='/app/anclav' proxy '/run/s.route'",
        ] {
            assert!(text.contains(pinned), "{pinned} missing: {text}");
        }
        for never in ["IdentityFile", "accept-new", "keyboard-interactive"] {
            assert!(!text.contains(never), "{never} in {text}");
        }
        assert_eq!(
            env(&call),
            [
                "PATH=/usr/bin:/bin:/usr/sbin:/sbin",
                "SSH_ASKPASS=/app/anclav",
                "SSH_ASKPASS_REQUIRE=force",
                "ANCLAV_ASKPASS=/run/s.ask",
            ]
        );

        let login = Login::Password {
            askpass: Path::new("/app/anclav"),
            socket,
            method: PasswordMethod::KeyboardInteractive,
        };
        let text = line(&call_as(&server(), &once_paths(), Path::new("/a"), &login, &[]).args);
        for pinned in [
            "PasswordAuthentication=no",
            "KbdInteractiveAuthentication=yes",
            "PreferredAuthentications=keyboard-interactive",
        ] {
            assert!(text.contains(pinned), "{pinned} missing: {text}");
        }
    }

    #[test]
    fn the_picked_key_is_the_only_one_offered_without_an_agent() {
        let file = PathBuf::from("/home/me/.ssh/id_ed25519");
        let login = Login::OwnKey { file: &file };
        let call = call_as(&server(), &once_paths(), Path::new("/app/anclav"), &login, &[]);
        let text = line(&call.args);
        for pinned in [
            "BatchMode=yes",
            "IdentitiesOnly=yes",
            "IdentityAgent=none",
            "PasswordAuthentication=no",
            "KbdInteractiveAuthentication=no",
            "PreferredAuthentications=publickey",
            "IdentityFile=/home/me/.ssh/id_ed25519",
            "StrictHostKeyChecking=yes",
            "ForwardAgent=no",
        ] {
            assert!(text.contains(pinned), "{pinned} missing: {text}");
        }
        assert_eq!(text.matches("IdentityFile=").count(), 1, "{text}");
        assert_eq!(
            env(&call),
            ["PATH=/usr/bin:/bin:/usr/sbin:/sbin"],
            "no SSH_AUTH_SOCK"
        );
    }

    #[test]
    fn the_apps_own_logins_still_pin_at_the_first_contact() {
        let login = Login::App { own_agent: None };
        let text = line(&call_as(&server(), &once_paths(), Path::new("/a"), &login, &[]).args);
        assert!(text.contains("StrictHostKeyChecking=accept-new"), "{text}");
        assert!(text.contains("BatchMode=yes"), "{text}");
    }
}
