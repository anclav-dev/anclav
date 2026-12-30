//! Two independent loopback sshd instances. The target is reachable directly,
//! so its connection count detects a fallback even if authentication fails.
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

mod support;

use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use anclav_domain::{ProxyNames, SshExit};
use anclav_net::{SshTunnel, SshTunnelConfig, probe_ssh_host_key_via};
use support::{Sshd, echo, eventually, through_exit, user};
use zeroize::Zeroizing;

fn endpoint(dir: &Path, pass: &str) -> (Sshd, SshExit) {
    fs::create_dir(dir).unwrap();
    let key = dir.join("client");
    assert!(
        Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", pass, "-f"])
            .arg(&key)
            .status()
            .unwrap()
            .success()
    );
    let sshd = Sshd::start(dir, &fs::read_to_string(dir.join("client.pub")).unwrap());
    let pin = fs::read_to_string(dir.join("host_ed25519.pub")).unwrap();
    let exit = SshExit::new(
        "127.0.0.1",
        sshd.port,
        &user(),
        pin.trim(),
        ProxyNames::Proxy,
        fs::read_to_string(key).unwrap(),
        Some(pass.to_owned()),
    )
    .unwrap();
    (sshd, exit)
}

#[test]
fn jump_checks_both_keys_and_reconnects_only_through_the_bastion() {
    if !Path::new(support::SSHD).exists() {
        eprintln!("no sshd here: skipped");
        return;
    }
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    let (bastion, first) = endpoint(&dir.path().join("b"), "first pass");
    let (server, target) = endpoint(&dir.path().join("t"), "second pass");
    let work = dir.path().join("work 'ключ");
    fs::create_dir(&work).unwrap();

    let mut jump = anclav_domain::SshJumpHost::new(
        &first.host,
        first.port,
        &first.user,
        &first.host_key,
        first.private_key.clone(),
        first.passphrase.clone(),
    )
    .unwrap();
    let pin = jump.host_key.clone();
    jump.host_key.clone_from(&target.host_key);
    assert!(probe_ssh_host_key_via(&target.host, target.port, &jump).is_err());
    assert_eq!(server.connections(), 0);
    jump.host_key = pin;
    let observed = probe_ssh_host_key_via(&target.host, target.port, &jump).unwrap();
    assert_eq!(observed.host_key, target.host_key);
    assert_eq!(server.connections(), 1);

    let mut cfg = SshTunnelConfig {
        host: target.host.clone(),
        port: target.port,
        user: target.user.clone(),
        known_hosts_line: target
            .known_hosts_line()
            .replace(&target.host_key, &jump.host_key),
        private_key: Zeroizing::new(target.private_key.clone()),
        passphrase: target.passphrase.clone().map(Zeroizing::new),
        jump: Some(Box::new(jump)),
        route: None,
    };
    assert!(SshTunnel::start(&work, &cfg, None).is_err());
    cfg.known_hosts_line = target.known_hosts_line();
    let long = dir.path().join("x".repeat(128));
    fs::create_dir(&long).unwrap();
    assert!(SshTunnel::start(&long, &cfg, None).is_err());
    assert_eq!(fs::read_dir(long).unwrap().count(), 0);
    let mut tunnel = SshTunnel::start(&work, &cfg, None).unwrap();
    let socket = tunnel.socket().to_owned();
    let port = echo();
    assert!(through_exit(&socket, port));
    let before = server.connections();
    let attempts = bastion.connections();
    let authorized = dir.path().join("b/authorized_keys");
    let key = fs::read(&authorized).unwrap();
    fs::write(&authorized, b"").unwrap();
    let pid = rustix::process::Pid::from_raw(i32::try_from(tunnel.pid().unwrap()).unwrap()).unwrap();
    rustix::process::kill_process(pid, rustix::process::Signal::TERM).unwrap();
    assert!(eventually(Duration::from_secs(12), || bastion.connections() >= attempts + 2));
    assert!(!through_exit(&socket, port));
    assert_eq!(server.connections(), before);
    fs::write(authorized, key).unwrap();
    assert!(eventually(Duration::from_secs(20), || through_exit(
        &socket, port
    )));
    tunnel.stop();
    assert!(!socket.exists());
    assert_eq!(fs::read_dir(work).unwrap().count(), 0);
}
