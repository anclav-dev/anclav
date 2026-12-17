//! The Direct VPS browser's backstop (W32-06): its preferences send everything
//! through the egress socket (`direct_egress`), and the kernel makes sure nothing
//! else is possible. The browser runs in a network namespace of its own with no
//! interface but a down loopback: the egress socket, the X display and the
//! session bus are Unix sockets on the file system and still reach it, while any
//! TCP or UDP it opened itself (a preference that did not apply, a proxy setting
//! an extension changed) goes nowhere. Without a way to make such a namespace on
//! the server, the browser does not start.

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use rustix::process::{Pid, Signal, kill_process};

/// How the browser is put in a network namespace of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Jail {
    /// `unshare` (util-linux): a user and a network namespace, then the browser
    /// itself (it `exec`s, so the browser keeps its process).
    Unshare,
    /// bubblewrap: the same where unprivileged user namespaces are allowed only to
    /// it (Ubuntu 24.04 and later); it stays the browser's parent.
    Bwrap,
}

/// Why the browser is not started when neither works.
pub(crate) const NO_JAIL: &str = "The browser cannot be confined to its proxy on this VPS: it needs \
     bubblewrap or unprivileged user namespaces. Run in Terminal:\nsudo apt-get install -y bubblewrap";

impl Jail {
    fn program(self) -> &'static str {
        match self {
            Self::Unshare => "unshare",
            Self::Bwrap => "bwrap",
        }
    }

    fn args(self) -> &'static [&'static str] {
        match self {
            Self::Unshare => &["--user", "--map-current-user", "--net", "--"],
            Self::Bwrap => &["--dev-bind", "/", "/", "--unshare-net", "--die-with-parent", "--"],
        }
    }

    /// A command that runs `program` in this jail.
    pub(crate) fn command(self, program: &Path) -> Command {
        let mut cmd = Command::new(self.program());
        cmd.args(self.args()).arg(program);
        cmd
    }

    /// Asks the browser in the jail whose process is `outer` to quit the orderly
    /// way: bubblewrap stays its parent and would end it abruptly, so the
    /// browser itself (bubblewrap's child) gets the signal.
    pub(crate) fn ask_to_quit(self, outer: u32) {
        if self != Self::Bwrap {
            return;
        }
        let children = fs::read_to_string(format!("/proc/{outer}/task/{outer}/children")).unwrap_or_default();
        for pid in children.split_whitespace().filter_map(|p| p.parse::<i32>().ok()) {
            if let Some(pid) = Pid::from_raw(pid) {
                let _ = kill_process(pid, Signal::TERM);
            }
        }
    }
}

/// The first jail that works on this server, tried for real.
pub(crate) fn find() -> Result<Jail, &'static str> {
    [Jail::Unshare, Jail::Bwrap]
        .into_iter()
        .find(|jail| {
            jail.command(Path::new("true"))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        })
        .ok_or(NO_JAIL)
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::net::TcpListener;
    use std::os::unix::net::UnixListener;

    use super::*;

    /// Runs `script` with python3 in the jail; whether it succeeded.
    fn in_jail(jail: Jail, script: &str) -> bool {
        jail.command(Path::new("python3"))
            .args(["-c", script])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    #[test]
    fn a_program_in_the_jail_reaches_unix_sockets_and_no_tcp_at_all() {
        let jail = match find() {
            Ok(jail) => jail,
            Err(why) => {
                // No way to confine it: the browser refuses to start (the server's
                // setup hint says what to install).
                assert_eq!(why, NO_JAIL);
                return;
            }
        };
        let tcp = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = tcp.local_addr().unwrap().port();
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("egress.sock");
        let _unix = UnixListener::bind(&sock).unwrap();
        let unix = format!(
            "import socket; s = socket.socket(socket.AF_UNIX); s.connect({:?})",
            sock.display().to_string()
        );
        assert!(
            in_jail(jail, &unix),
            "the egress socket is out of reach in {jail:?}"
        );
        for target in [format!("('127.0.0.1', {port})"), "('1.1.1.1', 443)".to_owned()] {
            let tcp = format!("import socket; socket.create_connection({target}, timeout=3)");
            assert!(!in_jail(jail, &tcp), "{target} reached from {jail:?}");
        }
        let udp = "import socket; s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); s.sendto(b'x', ('1.1.1.1', 53))";
        assert!(!in_jail(jail, udp), "UDP went out from {jail:?}");
    }
}
