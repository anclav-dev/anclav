#![allow(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use super::*;

const KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOq7b0n5q1ZK8yVdQX1H0X3wV2yJzW0bq7JcP6m2uT0a";

#[test]
fn ssh_refusals_are_read_from_its_words() {
    for (said, want) in [
        (
            "root@203.0.113.5: Permission denied (publickey,password).",
            Some(SshRefusal::Denied { keys_only: false }),
        ),
        (
            "deploy@box: Permission denied (publickey,keyboard-interactive).",
            Some(SshRefusal::Denied { keys_only: false }),
        ),
        (
            "deploy@box: Permission denied (publickey).",
            Some(SshRefusal::Denied { keys_only: true }),
        ),
        (
            "Received disconnect from 1.2.3.4 port 22:2: Too many authentication failures",
            Some(SshRefusal::Denied { keys_only: false }),
        ),
        (
            "@@@@@@@\n@    WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED!     @\nHost key verification failed.",
            Some(SshRefusal::HostKeyChanged),
        ),
        (
            "ssh: connect to host 203.0.113.5 port 2222: Connection refused",
            Some(SshRefusal::NoAnswer),
        ),
        (
            "ssh: connect to host box port 22: Operation timed out",
            Some(SshRefusal::NoAnswer),
        ),
        (
            "ssh: Could not resolve hostname nowhere.invalid: nodename nor servname provided, or not known",
            Some(SshRefusal::NoAnswer),
        ),
        (
            "kex_exchange_identification: read: Connection reset by peer",
            None,
        ),
        ("", None),
    ] {
        assert_eq!(SshRefusal::read(said), want, "{said:?}");
    }
}

fn run(home: &Path, stdin: &str) -> (bool, String) {
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(add_login_key_script())
        .env_clear()
        .env("HOME", home)
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn the_key_is_appended_once_and_nothing_else_changes() {
    use std::os::unix::fs::PermissionsExt;

    let home = tempfile::tempdir().unwrap();
    assert!(run(home.path(), &format!("{KEY}\n")).0, "a fresh home");
    let ssh = home.path().join(".ssh");
    let ak = ssh.join("authorized_keys");
    assert_eq!(std::fs::read_to_string(&ak).unwrap(), format!("{KEY}\n"));
    assert_eq!(
        std::fs::metadata(&ssh).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(
        std::fs::metadata(&ak).unwrap().permissions().mode() & 0o777,
        0o600
    );

    // The person's own lines stay; one without a final newline gets one first.
    std::fs::write(&ak, "ssh-rsa AAAAB3Nz mine").unwrap();
    assert!(run(home.path(), &format!("{KEY}\n")).0);
    assert!(run(home.path(), &format!("{KEY}\n")).0, "twice");
    assert_eq!(
        std::fs::read_to_string(&ak).unwrap(),
        format!("ssh-rsa AAAAB3Nz mine\n{KEY}\n")
    );

    // A commented-out copy is not the key being there.
    std::fs::write(&ak, format!("# {KEY}\n")).unwrap();
    assert!(run(home.path(), &format!("{KEY}\n")).0);
    assert_eq!(std::fs::read_to_string(&ak).unwrap(), format!("# {KEY}\n{KEY}\n"));
}

#[test]
fn the_script_refuses_what_is_not_one_key_line() {
    let home = tempfile::tempdir().unwrap();
    for bad in [
        String::new(),
        "\n".to_owned(),
        "command=\"sh\" ssh-ed25519 AAAA\n".to_owned(),
        format!("{KEY}\n{KEY}\n"),
        "ssh-ed25519\n".to_owned(),
    ] {
        let (ok, said) = run(home.path(), &bad);
        assert!(!ok, "{bad:?}: {said}");
    }
    assert!(!home.path().join(".ssh").exists(), "nothing made");

    std::fs::write(home.path().join(".ssh"), "").unwrap();
    let (ok, said) = run(home.path(), &format!("{KEY}\n"));
    assert!(!ok && said.contains(".ssh is not a folder"), "{said}");
}

#[test]
fn the_script_runs_as_sh_c_in_single_quotes() {
    let script = add_login_key_script();
    assert!(!script.contains('\''), "no single quote");
    for never in ["rm ", "mv ", " > \"$AK\"", "chown", "sudo"] {
        assert!(!script.contains(never), "{never:?} in the script");
    }
}

#[test]
fn a_password_goes_by_the_one_way_the_server_listed() {
    for (said, want) in [
        (
            "root@box: Permission denied (publickey,password).",
            PasswordMethod::Password,
        ),
        (
            "root@box: Permission denied (publickey,password,keyboard-interactive).",
            PasswordMethod::Password,
        ),
        (
            "root@box: Permission denied (publickey,keyboard-interactive).",
            PasswordMethod::KeyboardInteractive,
        ),
        (
            "root@box: Permission denied (publickey).",
            PasswordMethod::Password,
        ),
        ("", PasswordMethod::Password),
    ] {
        assert_eq!(PasswordMethod::read(said), want, "{said:?}");
    }
    assert_eq!(
        PasswordMethod::KeyboardInteractive.ssh_name(),
        "keyboard-interactive"
    );
}
