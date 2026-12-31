//! The tunnel running, with a stand-in for `ssh` that serves the `-D` socket and
//! real `ssh-agent`, `ssh-add` and `ssh-keygen` (ADR 0035).

use std::fs::{self, Permissions};
use std::os::unix::fs::{FileTypeExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process, test_kill_process};
use zeroize::Zeroizing;

use super::tests::sample_cfg;
use super::*;

/// Serves `SOCKS5` greetings on the socket in argv[2] (after `-D`, as `ssh` shows
/// it), made with `argv[3]` as umask.
const SERVE: &str = r"import os, socket, sys
os.umask(int(sys.argv[3], 8))
s = socket.socket(socket.AF_UNIX)
s.bind(sys.argv[2])
s.listen(8)
while True:
    c, _ = s.accept()
    if c.recv(3) == b'\x05\x01\x00':
        c.sendall(b'\x05\x00')
    c.close()
";

/// A stand-in for `ssh`: notes what it was given and what its directory holds
/// (and what the agent holds) in `out`, then serves its `-D` socket.
fn fake_ssh(dir: &Path, umask: &str) -> (PathBuf, PathBuf) {
    fake_ssh_noting(dir, umask, None)
}

/// The same, also noting what `pid_file` holds once it names two processes.
fn fake_ssh_noting(dir: &Path, umask: &str, pid_file: Option<&Path>) -> (PathBuf, PathBuf) {
    let pids = pid_file.map_or_else(String::new, |pf| {
        format!(
            "pf='{}'; i=0\n\
             while [ $i -lt 60 ] && [ \"$(grep -c . \"$pf\" 2>/dev/null)\" != 2 ]; do sleep 0.05; i=$((i+1)); done\n\
             echo \"pids $(tr '\\n' ' ' < \"$pf\")\" > '{}'\n",
            pf.display(),
            dir.join("pids").display()
        )
    });
    let out = dir.join("seen");
    let serve = dir.join("serve.py");
    fs::write(&serve, SERVE).unwrap();
    let script = format!(
        "#!/bin/sh\n\
         sock=''; agent=''; prev=''\n\
         for a in \"$@\"; do\n\
           [ \"$prev\" = '-D' ] && sock=\"$a\"\n\
           case \"$a\" in IdentityAgent=*) agent=\"${{a#IdentityAgent=}}\";; esac\n\
           prev=\"$a\"\n\
         done\n\
         {{ echo \"args $*\"; echo \"askpass ${{SSH_ASKPASS:-none}}\"; ls -A \"$(dirname \"$sock\")\"; \
            SSH_AUTH_SOCK=\"$agent\" ssh-add -l; }} > '{out}' 2>&1\n\
         {pids}\
         exec python3 '{serve}' -D \"$sock\" {umask}\n",
        out = out.display(),
        serve = serve.display(),
    );
    let bin = dir.join("fake-ssh");
    fs::write(&bin, script).unwrap();
    fs::set_permissions(&bin, Permissions::from_mode(0o700)).unwrap();
    (bin, out)
}

/// A new ed25519 key, with `passphrase` when given.
fn key(dir: &Path, passphrase: &str) -> Zeroizing<String> {
    let path = dir.join(format!("k{}", passphrase.len()));
    let made = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-C", "test", "-N", passphrase, "-f"])
        .arg(&path)
        .stdin(Stdio::null())
        .status()
        .unwrap();
    assert!(made.success());
    let key = Zeroizing::new(fs::read_to_string(&path).unwrap());
    fs::remove_file(&path).unwrap();
    fs::remove_file(path.with_extension("pub")).unwrap();
    key
}

fn cfg(dir: &Path, passphrase: Option<&str>) -> SshTunnelConfig {
    let mut cfg = sample_cfg(passphrase);
    cfg.private_key = key(dir, passphrase.unwrap_or(""));
    cfg
}

fn run_dir(tmp: &Path, name: &str) -> PathBuf {
    let base = tmp.join(name);
    fs::create_dir(&base).unwrap();
    base
}

fn start(
    base: &Path,
    cfg: &SshTunnelConfig,
    bin: &Path,
    pid_file: Option<&Path>,
) -> Result<SshTunnel, SshTunnelError> {
    SshTunnel::start_inner(base, cfg, pid_file, bin.as_os_str(), Duration::from_secs(5))
}

fn mode_of(path: &Path) -> u32 {
    fs::symlink_metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn the_tunnel_listens_on_a_private_socket_and_no_key_or_passphrase_touches_a_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let pid_file = tmp.path().join(SSH_EXIT_PID_FILE);
    let (bin, seen) = fake_ssh_noting(tmp.path(), "177", Some(&pid_file));
    let base = run_dir(tmp.path(), "it's-run");
    let cfg = cfg(tmp.path(), Some("p@ss'word"));
    let mut tunnel = start(&base, &cfg, &bin, Some(&pid_file)).unwrap();

    let socket = tunnel.socket().to_owned();
    assert!(fs::symlink_metadata(&socket).unwrap().file_type().is_socket());
    assert_eq!(mode_of(&socket), 0o600);
    assert_eq!(mode_of(socket.parent().unwrap()), 0o700);
    let seen = fs::read_to_string(seen).unwrap();
    assert!(seen.contains(&format!("-D {}", socket.display())), "{seen}");
    assert!(!seen.contains("127.0.0.1"), "{seen}");
    // The agent had the key (so the passphrase reached `ssh-add`), `ssh` was given
    // no askpass, and the directory held nothing secret while `ssh` ran.
    assert!(seen.contains("ED25519"), "{seen}");
    assert!(seen.contains("askpass none"), "{seen}");
    for line in seen.lines().skip(2).take_while(|l| !l.contains("ED25519")) {
        assert!(
            ["a", "id.pub", "known_hosts", "ssh.err"].contains(&line),
            "{line} in {seen}"
        );
    }
    // Once up, the agent is gone too.
    let left: Vec<String> = fs::read_dir(socket.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        !left
            .iter()
            .any(|n| ["a", "p", "askpass", "id.pub"].contains(&n.as_str())),
        "{left:?}"
    );
    assert_eq!(
        fs::read_to_string(&pid_file).unwrap().trim(),
        tunnel.pid().unwrap().to_string()
    );
    // While it started, the PID file named `ssh` and its agent, for the reapers.
    let noted = fs::read_to_string(tmp.path().join("pids")).unwrap();
    let noted: Vec<&str> = noted
        .trim()
        .trim_start_matches("pids")
        .split_whitespace()
        .collect();
    assert_eq!(noted.len(), 2, "{noted:?}");
    assert_eq!(noted[0], tunnel.pid().unwrap().to_string());

    let pid = tunnel.pid().unwrap();
    tunnel.stop();
    assert!(!tunnel.is_alive() && tunnel.pid().is_none() && !pid_file.exists());
    assert!(!socket.parent().unwrap().exists());
    assert!(test_kill_process(Pid::from_raw(i32::try_from(pid).unwrap()).unwrap()).is_err());
}

#[test]
fn a_socket_others_could_open_is_never_taken_for_the_tunnel() {
    let tmp = tempfile::tempdir().unwrap();
    let (bin, _) = fake_ssh(tmp.path(), "000");
    let base = run_dir(tmp.path(), "run");
    let err = SshTunnel::start_inner(
        &base,
        &cfg(tmp.path(), None),
        None,
        bin.as_os_str(),
        Duration::from_millis(1500),
    );
    assert!(matches!(err, Err(SshTunnelError::StartupTimeout)), "{err:?}");
    assert_eq!(fs::read_dir(&base).unwrap().count(), 0);
}

#[test]
fn ssh_is_started_again_when_it_drops_and_the_tunnel_comes_back() {
    let tmp = tempfile::tempdir().unwrap();
    let (bin, _) = fake_ssh(tmp.path(), "177");
    let base = run_dir(tmp.path(), "run");
    let mut tunnel = start(&base, &cfg(tmp.path(), None), &bin, None).unwrap();
    let reconnects = tunnel.reconnects();
    assert_eq!(reconnects.load(std::sync::atomic::Ordering::Acquire), 0);
    let first = tunnel.pid().unwrap();
    let _ = kill_process(
        Pid::from_raw(i32::try_from(first).unwrap()).unwrap(),
        Signal::KILL,
    );
    let since = Instant::now();
    while !(tunnel.pid().is_some_and(|p| p != first) && ops::socket_ready(tunnel.socket())) {
        assert!(
            since.elapsed() < Duration::from_secs(10),
            "the tunnel did not come back"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(tunnel.is_alive());
    assert!(reconnects.load(std::sync::atomic::Ordering::Acquire) >= 1);
    tunnel.stop();
    assert!(!tunnel.is_alive());
}

#[test]
fn ssh_goes_down_with_the_process_that_started_it() {
    let tmp = tempfile::tempdir().unwrap();
    let (bin, _) = fake_ssh(tmp.path(), "177");
    let base = run_dir(tmp.path(), "run");
    let mut tunnel = start(&base, &cfg(tmp.path(), None), &bin, None).unwrap();
    let first = Pid::from_raw(i32::try_from(tunnel.pid().unwrap()).unwrap()).unwrap();
    // The VMM's end of the watchdog's pipe closes, as when libkrun ends the process.
    tunnel.running.sever_watchdog();
    let since = Instant::now();
    while test_kill_process(first).is_ok() {
        assert!(since.elapsed() < Duration::from_secs(5), "ssh outlived its VMM");
        std::thread::sleep(Duration::from_millis(50));
    }
    tunnel.stop();
}

#[test]
fn a_wrong_passphrase_fails_the_start_without_hanging() {
    let tmp = tempfile::tempdir().unwrap();
    let (bin, _) = fake_ssh(tmp.path(), "177");
    let base = run_dir(tmp.path(), "run");
    let mut wrong = cfg(tmp.path(), Some("right"));
    wrong.passphrase = Some(Zeroizing::new("wrong".to_owned()));
    let since = Instant::now();
    let err = start(&base, &wrong, &bin, None).unwrap_err();
    assert!(since.elapsed() < Duration::from_secs(8), "{err}");
    assert!(
        matches!(err, SshTunnelError::StartupFailed(ref m) if m.contains("ssh-add")),
        "{err}"
    );
    assert_eq!(fs::read_dir(&base).unwrap().count(), 0);
}

#[test]
fn a_failing_ssh_cleans_up_and_never_reports_key_lines() {
    let tmp = tempfile::tempdir().unwrap();
    let bin = tmp.path().join("fake-ssh-fail");
    fs::write(
        &bin,
        "#!/bin/sh\necho '-----BEGIN OPENSSH PRIVATE KEY-----' >&2\necho 'Host key verification failed.' >&2\nexit 255\n",
    )
    .unwrap();
    fs::set_permissions(&bin, Permissions::from_mode(0o700)).unwrap();
    let base = run_dir(tmp.path(), "run");
    let pid_file = tmp.path().join(SSH_EXIT_PID_FILE);
    let err = start(&base, &cfg(tmp.path(), None), &bin, Some(&pid_file)).unwrap_err();
    assert!(matches!(
        err,
        SshTunnelError::StartupFailed(ref msg)
            if msg.contains("Host key verification failed.") && !msg.contains("PRIVATE KEY")
    ));
    assert_eq!(fs::read_dir(&base).unwrap().count(), 0);
    assert!(!pid_file.exists(), "pid_file must be removed on launch failure");

    let hang = tmp.path().join("fake-ssh-hang");
    fs::write(&hang, "#!/bin/sh\nexec sleep 60\n").unwrap();
    fs::set_permissions(&hang, Permissions::from_mode(0o700)).unwrap();
    let err = SshTunnel::start_inner(
        &base,
        &cfg(tmp.path(), None),
        Some(&pid_file),
        hang.as_os_str(),
        Duration::from_millis(300),
    );
    assert!(matches!(err, Err(SshTunnelError::StartupTimeout)));
    assert_eq!(fs::read_dir(&base).unwrap().count(), 0);
    assert!(!pid_file.exists(), "pid_file must be removed on startup timeout");
}

#[test]
fn the_agent_is_named_as_it_starts_and_ends_with_the_process_that_started_it() {
    let tmp = tempfile::tempdir().unwrap();
    let work = run_dir(tmp.path(), "w");
    let key = key(tmp.path(), "");
    let noted = std::cell::Cell::new(None);
    let mut agent = agent::Agent::start(&work, &key, None, &|pid| {
        noted.set(Some(pid));
        Ok(())
    })
    .unwrap();
    assert_eq!(noted.get(), Some(agent.pid()));
    // The VMM's end of the agent's watchdog pipe closes, as when libkrun ends it.
    agent.sever_watchdog();
    let since = Instant::now();
    while !agent.ended() {
        assert!(
            since.elapsed() < Duration::from_secs(5),
            "the agent outlived its VMM"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}
