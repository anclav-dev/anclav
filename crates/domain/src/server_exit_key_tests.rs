#![allow(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::io::Write as _;
use std::process::{Command, Stdio};

use super::*;

const PUBLIC: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOq7b0n5q1ZK8yVdQX1H0X3wV2yJzW0bq7JcP6m2uT0a";

/// An OpenSSH private key file around `public_blob`, its private section junk:
/// only the public part is read.
fn key_file(public_blob: &[u8]) -> String {
    let string = |b: &[u8]| {
        let mut out = u32::try_from(b.len()).unwrap().to_be_bytes().to_vec();
        out.extend_from_slice(b);
        out
    };
    let mut bytes = b"openssh-key-v1\0".to_vec();
    for part in [&b"none"[..], b"none", b""] {
        bytes.extend(string(part));
    }
    bytes.extend([0, 0, 0, 1]);
    bytes.extend(string(public_blob));
    bytes.extend(string(b"private section"));
    let kind = "OPENSSH";
    format!(
        "-----BEGIN {kind} PRIVATE KEY-----\n{}\n-----END {kind} PRIVATE KEY-----\n",
        STANDARD.encode(bytes)
    )
}

#[test]
fn an_exit_key_line_only_forwards_and_limits_remote_listens_where_openssh_can() {
    let login = exit_key_line(&format!("{PUBLIC} person@laptop"), ExitKeyHolder::Login, None).unwrap();
    assert_eq!(
        login,
        format!("restrict,port-forwarding,command=\"/bin/false\" {PUBLIC} anclav-exit")
    );
    assert!(!login.contains("person@laptop"));
    let tunnel = exit_key_line(PUBLIC, ExitKeyHolder::Tunnel, Some((9, 6))).unwrap();
    assert_eq!(
        tunnel,
        format!(
            "restrict,port-forwarding,permitlisten=\"127.0.0.1:1\",command=\"/bin/false\" {PUBLIC} exit-key"
        )
    );
    let old = exit_key_line(PUBLIC, ExitKeyHolder::Tunnel, Some((7, 6))).unwrap();
    assert!(
        !old.contains("permitlisten"),
        "an older sshd would drop the whole line"
    );
    assert!(exit_key_line("ssh-ed25519 not!base64", ExitKeyHolder::Login, None).is_err());
    assert!(
        exit_key_line(
            &format!("{PUBLIC}\nssh-ed25519 AAAA"),
            ExitKeyHolder::Tunnel,
            None
        )
        .is_err()
    );
}

#[test]
fn the_probe_tells_how_root_runs_and_which_openssh_is_there() {
    let probe = ExitKeyProbe::parse("root=sudo\nopenssh=OpenSSH_9.6p1 Ubuntu-3ubuntu13, OpenSSL 3.0.13\n");
    assert_eq!(probe.root, Some(RootBy::Sudo));
    assert_eq!(probe.openssh, Some((9, 6)));
    assert_eq!(
        ExitKeyProbe::parse("root=login\nopenssh=\n").root,
        Some(RootBy::Login)
    );
    let none = ExitKeyProbe::parse("root=none\nopenssh=sh: ssh: not found\n");
    assert_eq!((none.root, none.openssh), (None, None));
    assert!(!EXIT_KEY_PROBE["sh -c '".len()..EXIT_KEY_PROBE.len() - 1].contains('\''));
}

#[test]
fn the_public_half_is_read_from_the_private_key_file() {
    let blob = STANDARD.decode(PUBLIC.split(' ').nth(1).unwrap()).unwrap();
    assert_eq!(exit_key_public(&key_file(&blob)).as_deref(), Some(PUBLIC));
    assert_eq!(exit_key_public("not a key"), None);
    assert_eq!(exit_key_public(&key_file(b"\0\0\0\x07ssh-rsa")), None);
}

#[test]
fn the_tunnel_script_keeps_the_user_without_a_shell_or_its_own_keys() {
    let script = tunnel_key_script();
    assert!(!script.contains('\''), "runs as sh -c '<script>'");
    // `nclave` also covers `enclave` and the former project name.
    for word in ["anclav", "nclave"] {
        assert!(!script.contains(word), "a neutral user: {word}");
    }
    assert!(script.contains("--shell \"$NOLOGIN\""));
    assert!(script.contains("chown root:root \"$T\"; chmod 644 \"$T\"; mv -f \"$T\" \"$AK\""));
    assert!(script.contains("is in other groups"));
    assert!(script.contains(" $PUB exit-key"), "a key's old line goes first");
}

fn run(script: &str, home: &std::path::Path, stdin: &str) -> bool {
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(script)
        .env("HOME", home)
        .stdin(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    child.wait().unwrap().success()
}

#[test]
fn the_login_scripts_add_the_line_once_and_take_only_it_out() {
    let home = tempfile::tempdir().unwrap();
    let ssh = home.path().join(".ssh");
    std::fs::create_dir_all(&ssh).unwrap();
    std::fs::write(ssh.join("authorized_keys"), "ssh-ed25519 AAAAother login").unwrap();
    let line = exit_key_line(PUBLIC, ExitKeyHolder::Login, Some((9, 6))).unwrap();
    let install = install_exit_key_script();
    assert!(run(install, home.path(), &format!("{line}\n")));
    assert!(run(install, home.path(), &format!("{line}\n")));
    assert!(
        !run(install, home.path(), &format!("{PUBLIC}\n")),
        "an unrestricted line is refused"
    );
    let kept = std::fs::read_to_string(ssh.join("authorized_keys")).unwrap();
    assert_eq!(kept, format!("ssh-ed25519 AAAAother login\n{line}\n"));

    assert!(run(remove_exit_key_script(), home.path(), &format!("{PUBLIC}\n")));
    let left = std::fs::read_to_string(ssh.join("authorized_keys")).unwrap();
    assert_eq!(left, "ssh-ed25519 AAAAother login\n");
    assert!(
        run(remove_exit_key_script(), home.path(), &format!("{PUBLIC}\n")),
        "gone already"
    );
}
