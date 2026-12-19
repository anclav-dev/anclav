//! The Direct VPS browser's backstop (W32-06): its preferences send everything
//! through the egress socket (`direct_egress`), and the kernel makes sure nothing
//! else is possible. The browser runs in a network namespace of its own with no
//! interface but a down loopback: the egress socket, the X display and the
//! session bus are Unix sockets on the file system and still reach it, while any
//! TCP or UDP it opened itself (a preference that did not apply, a proxy setting
//! an extension changed) goes nowhere. Without a way to make such a namespace on
//! the server, the browser does not start.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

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
            // Never pass `--die-with-parent`: `direct_daemon` handles each
            // control request on a short-lived worker thread, and Linux binds
            // `PR_SET_PDEATHSIG` to the spawning TID (so thread exit sends
            // `SIGKILL` to `bwrap` right after `Open` returns). Systemd
            // `KillMode=mixed` and `DirectBrowser::close`/`Drop` own cleanup.
            Self::Bwrap => &["--dev-bind", "/", "/", "--unshare-net", "--"],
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

    /// Stops a jailed browser process cleanly: for `Bwrap`, signals the inner
    /// child via `ask_to_quit` and waits up to `grace` before falling back to
    /// terminating `bwrap` itself; for `Unshare`, terminates directly.
    pub(crate) fn stop(self, child: &mut Child, grace: Duration, fallback_grace: Duration) {
        match self {
            Self::Bwrap => {
                self.ask_to_quit(child.id());
                if !wait_for_exit(child, grace) {
                    terminate_child(child, fallback_grace);
                }
            }
            Self::Unshare => terminate_child(child, grace),
        }
    }
}

pub(crate) fn wait_for_exit(child: &mut Child, grace: Duration) -> bool {
    let deadline = Instant::now() + grace;
    loop {
        if child.try_wait().ok().flatten().is_some() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(25));
    }
}

pub(crate) fn terminate_child(child: &mut Child, grace: Duration) {
    if child.try_wait().ok().flatten().is_some() {
        return;
    }
    if let Ok(raw) = i32::try_from(child.id())
        && let Some(pid) = Pid::from_raw(raw)
    {
        let _ = kill_process(pid, Signal::TERM);
        if wait_for_exit(child, grace) {
            return;
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

const STARTUP_CHECK_STEPS: u8 = 3;
const STARTUP_CHECK_STEP: Duration = Duration::from_millis(50);

/// Live browser process group (`fox` inside its network jail, `Xvnc`, optional `openbox`).
pub(crate) struct RunningBrowser {
    pub(crate) jail: Jail,
    pub(crate) display: u8,
    pub(crate) xauth: PathBuf,
    pub(crate) xvnc: Child,
    pub(crate) wm: Option<Child>,
    pub(crate) fox: Child,
}

impl RunningBrowser {
    pub(crate) fn shutdown(mut self, fox_grace: Duration, aux_grace: Duration) {
        self.jail.stop(&mut self.fox, fox_grace, aux_grace);
        if let Some(mut wm) = self.wm {
            terminate_child(&mut wm, aux_grace);
        }
        terminate_child(&mut self.xvnc, aux_grace);
        let _ = fs::remove_file(&self.xauth);
    }

    /// Polls `wm`, `fox`, and `xvnc`. Returns `(exited, unexpected_error)`.
    pub(crate) fn reap(&mut self) -> (bool, Option<String>) {
        if self
            .wm
            .as_mut()
            .is_some_and(|w| w.try_wait().ok().flatten().is_some())
        {
            self.wm = None;
        }
        let mut exited = false;
        let mut failure = None;
        for (name, child) in [("camoufox", &mut self.fox), ("Xvnc", &mut self.xvnc)] {
            if let Some(status) = child.try_wait().ok().flatten() {
                exited = true;
                if failure.is_none() && !status.success() {
                    failure = Some(format!("{name} exited unexpectedly ({status})"));
                }
            }
        }
        (exited, failure)
    }
}

/// Waits briefly after spawning `fox` to catch immediate startup crashes
/// (missing `.so`, `bwrap` failure, profile errors, or early `Xvnc` death).
pub(crate) fn wait_startup(fox: &mut Child, xvnc: &mut Child) -> Result<(), String> {
    for _ in 0..STARTUP_CHECK_STEPS {
        thread::sleep(STARTUP_CHECK_STEP);
        if let Ok(Some(status)) = fox.try_wait() {
            return Err(format!("camoufox exited on startup ({status})"));
        }
        if let Ok(Some(status)) = xvnc.try_wait() {
            return Err(format!("Xvnc exited on startup ({status})"));
        }
    }
    Ok(())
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

#[cfg(test)]
mod lifecycle_tests {
    use super::*;

    #[test]
    fn bwrap_stop_waits_for_graceful_exit_without_sigterm_to_outer() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("got-term");
        let script = format!(
            "trap 'touch \"{}\"; exit 42' TERM; sleep 0.1; exit 0",
            marker.display()
        );
        let mut child = Command::new("sh")
            .args(["-c", &script])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        Jail::Bwrap.stop(&mut child, Duration::from_secs(2), Duration::from_millis(200));
        assert!(
            !marker.exists(),
            "Bwrap stop must not send SIGTERM to outer process while waiting for graceful exit"
        );
        assert!(child.wait().unwrap().success());
    }

    #[test]
    fn bwrap_stop_terminates_outer_after_grace_expires() {
        let mut child = Command::new("sh")
            .args(["-c", "sleep 30"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let start = Instant::now();
        Jail::Bwrap.stop(&mut child, Duration::from_millis(80), Duration::from_millis(300));
        assert!(start.elapsed() >= Duration::from_millis(70));
        assert!(child.try_wait().unwrap().is_some());
    }

    #[test]
    fn unshare_stop_sends_sigterm_directly() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("got-term");
        let ready = dir.path().join("ready");
        let script = format!(
            "trap 'touch \"{}\"; exit 0' TERM; touch \"{}\"; while true; do sleep 0.05; done",
            marker.display(),
            ready.display()
        );
        let mut child = Command::new("sh")
            .args(["-c", &script])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        while !ready.exists() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        Jail::Unshare.stop(&mut child, Duration::from_secs(2), Duration::from_millis(200));
        assert!(marker.exists(), "Unshare stop should send SIGTERM directly");
    }

    #[test]
    fn wait_startup_catches_immediate_fox_or_xvnc_death() {
        let mut dead_fox = Command::new("sh").args(["-c", "exit 127"]).spawn().unwrap();
        let mut live_xvnc = Command::new("sh").args(["-c", "sleep 5"]).spawn().unwrap();
        let err = wait_startup(&mut dead_fox, &mut live_xvnc).unwrap_err();
        terminate_child(&mut live_xvnc, Duration::from_millis(200));
        assert!(err.contains("camoufox exited on startup"), "{err}");

        let mut live_fox = Command::new("sh").args(["-c", "sleep 5"]).spawn().unwrap();
        let mut dead_xvnc = Command::new("sh").args(["-c", "exit 2"]).spawn().unwrap();
        let err = wait_startup(&mut live_fox, &mut dead_xvnc).unwrap_err();
        terminate_child(&mut live_fox, Duration::from_millis(200));
        assert!(err.contains("Xvnc exited on startup"), "{err}");
    }
}
